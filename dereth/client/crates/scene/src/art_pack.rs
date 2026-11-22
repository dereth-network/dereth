//! Art packs: models for retail objects, drawn by the remaster in place of the
//! objects they replace, and the one lookup that says which look draws an object.
//!
//! **Which look draws an object** ([`Looks::of`]): the art pack's model, when a pack is drawn and
//! has one for the object; otherwise the classic look's, when that look is chosen and stands for
//! the object; otherwise the world's own. Only pixels follow from it. The object's collision, its
//! physics and everything the server sees are the world's whichever look draws it.
//!
//! **A pack is a folder** ([`ArtPack::open_dir`]): `manifest.toml` at its top
//! ([`dereth_assets::art_pack`]), naming glTF 2.0 models by path, with their pictures beside them.
//! Everything is read through one function of a path ([`ArtPack::open`]). A model that will not
//! read is left out with a line saying why, and the rest of the pack is drawn.
//!
//! **Or the folder packed into one file** ([`ArtPack::open_packed`], [`packed`]): the same files,
//! read through the same paths, each a record, beside every picture already made as it is made
//! here, so the file opens without decoding or compressing a picture. [`ArtPack::open_path`]
//! opens either.
//!
//! **Packs stack** ([`ArtPack::open_stack`]): several, bottom first, open as one, a later pack's
//! model for an object, material for a ground or a retail picture, and `[lighting]` key winning
//! over an earlier one's. Each pack's manifest is read first and what a pack above it claims is
//! taken out of it ([`keep_winners`]), so only what is drawn is read. Below the stack, the classic
//! look and the world's own answer as they do for one pack.
//!
//! **A pack may lay the ground** ([`PackGround`]): a material for each retail terrain type it
//! covers, its pictures packed three to a material and brought to one size, so the presentation
//! holds them all in three arrays.
//!
//! **A pack may draw its own pictures in place of retail ones** ([`TextureMaterial`]): each
//! material names the retail pictures it stands for, and wherever a retail object or room is
//! drawn with one of them, the presentation draws it with the material on the object's own
//! coordinates and surface flags.
//!
//! **A pack draws only on a land it is made for** ([`ArtPack::is_made_for`],
//! [`dereth_assets::art_pack::Land`]): a stack is opened from those of its packs made for the land
//! of the world drawn ([`PackOpening::want`]), and opened again from others when a world on
//! another land is.
//!
//! **Pictures are compressed as they are read** ([`images::compressed`]): a model's pictures in
//! BC7, a ground material's colour and height in BC7, its normal in BC5, and its roughness and
//! occlusion in BC5 at half its size, a quarter of the memory or less of eight bits a channel.
//! A model's picture whose sides are not whole blocks of four is first stretched to the next
//! whole block on each side.

pub mod gltf;
pub mod images;
pub mod materials;
pub mod packed;
pub mod pictures;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use dereth_assets::art_pack::{
    ArtPackManifest, Credit, ManifestCover, ManifestGround, MANIFEST_FILE,
};

pub use dereth_assets::art_pack::{Category, Ground, Land};
use dereth_primitives::{DataId, Frame};

pub use gltf::VERTEX_FLOATS;
pub use images::Image;
pub use materials::TextureMaterial;
pub use pictures::Picture;

/// Which look draws an outdoor object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    /// The art pack's model, by the remaster.
    ArtPack,
    /// The classic look: another era's record of the object.
    Classic,
    /// The world's own record.
    Retail,
}

/// The looks an outdoor object may be drawn with, each asked in turn.
#[derive(Clone, Copy)]
pub struct Looks<'a> {
    /// Whether the art pack draws a model for an object, while a pack is drawn.
    pub pack: Option<&'a dyn Fn(DataId) -> bool>,
    /// Whether the classic look stands for an object (`true` for a building shell), while that
    /// look is chosen.
    pub classic: Option<&'a dyn Fn(DataId, bool) -> bool>,
}

impl std::fmt::Debug for Looks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Looks")
            .field("pack", &self.pack.is_some())
            .field("classic", &self.classic.is_some())
            .finish()
    }
}

impl Looks<'_> {
    /// The look that draws the object `id`, `building` for a building shell.
    #[must_use]
    pub fn of(&self, id: DataId, building: bool) -> Look {
        if self.pack.is_some_and(|has| has(id)) {
            Look::ArtPack
        } else if self.classic.is_some_and(|takes| takes(id, building)) {
            Look::Classic
        } else {
            Look::Retail
        }
    }
}

/// One outdoor object the art pack has a model for, where it stands in its block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackPlacement {
    /// The retail object.
    pub id: DataId,
    /// Its place and turn, block-local.
    pub frame: Frame,
    /// Its scale, the same on every axis.
    pub scale: f32,
}

/// A metallic-roughness material, its pictures by index into [`ArtPack::images`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackMaterial {
    /// The base colour factor, linear, with alpha.
    pub base_color: [f32; 4],
    /// The base colour picture.
    pub base_color_image: Option<u32>,
    /// The tangent-space normal picture.
    pub normal_image: Option<u32>,
    /// The normal picture's strength.
    pub normal_scale: f32,
    /// The metallic-roughness picture.
    pub metal_rough_image: Option<u32>,
    /// The metalness factor.
    pub metallic: f32,
    /// The roughness factor.
    pub roughness: f32,
    /// The occlusion picture.
    pub occlusion_image: Option<u32>,
    /// The occlusion's strength.
    pub occlusion_strength: f32,
    /// The alpha a pixel is cut below, for a cut-out material.
    pub alpha_cutoff: Option<f32>,
    /// Whether both faces are drawn.
    pub double_sided: bool,
}

/// One part of a level of detail: triangles of one material.
#[derive(Debug, Clone, PartialEq)]
pub struct PackPrimitive {
    /// [`VERTEX_FLOATS`] floats a vertex, model space, height up.
    pub vertices: Arc<Vec<f32>>,
    /// Three a triangle, counter-clockwise seen from the front.
    pub indices: Arc<Vec<u32>>,
    /// How it is drawn.
    pub material: PackMaterial,
}

/// One level of detail.
#[derive(Debug, Clone, PartialEq)]
pub struct PackLod {
    /// How far from the eye it is drawn, metres; infinite for a last level with no limit.
    pub distance: f32,
    /// Its parts.
    pub primitives: Vec<PackPrimitive>,
    /// For a level that is pictures of the model seen from round it, how they are laid out
    /// ([`dereth_assets::art_pack`] says how such a level is drawn).
    pub views: Option<dereth_assets::art_pack::Views>,
    /// Drawn into the sun's shadows alone, never into the view.
    pub shadows_only: bool,
}

/// One model of a pack.
#[derive(Debug, Clone, PartialEq)]
pub struct PackModel {
    /// The retail object it is drawn in place of.
    pub id: DataId,
    /// Cut-out growth: its cut-out materials (needles, leaves) are drawn from both sides and lit
    /// through from behind.
    pub foliage: bool,
    /// Which kind of thing it is, for the switches that turn a pack's models on by kind.
    pub category: Category,
    /// Its levels of detail, nearest first.
    pub lods: Vec<PackLod>,
    /// A sphere holding every level, model space: centre and radius.
    pub bounds: ([f32; 3], f32),
    /// Who made it, with what, and under which license.
    pub credit: Credit,
}

/// One primitive's vertices' parts (by their place in the setup) and their weights on each.
pub type Influences = (Arc<Vec<[u16; 4]>>, Arc<Vec<[f32; 4]>>);

/// A body's clip: each step's bones, their turns and places in the bind space ([`gltf::SkinClip`]).
pub type ClipSteps = Arc<Vec<Vec<(glam::Quat, glam::Vec3)>>>;

/// One of a body's own clips ([`gltf::SkinClip`]): its steps, its length, and the stride and blow
/// its animation names.
#[derive(Debug, Clone, PartialEq)]
pub struct PackClip {
    pub steps: ClipSteps,
    /// Each step's bones' scale, where the clip scales any ([`gltf::SkinClip::scales`]).
    pub scales: Arc<Vec<Vec<f32>>>,
    /// How long it lasts, in seconds.
    pub seconds: f32,
    /// How far the body travels in one round of it ([`gltf::SkinClip::stride`]).
    pub stride: Option<f32>,
    /// When its blow lands ([`gltf::SkinClip::hit`]).
    pub hit: Option<f32>,
}

/// One body of a pack, drawn in place of a setup's parts: its triangles in its bind space, each
/// vertex's parts and weights, and each part's inverse bind matrix ([`gltf::decode_skin`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PackSkin {
    /// The setup whose objects it is drawn for.
    pub setup: DataId,
    /// The palettes an object's look must carry one of for it to be drawn (none: the setup's
    /// other objects).
    pub palettes: Vec<u32>,
    /// Its parts, each of one material.
    pub primitives: Vec<PackPrimitive>,
    /// For each of [`Self::primitives`], each vertex's joints (a part's place in the setup, or a
    /// bone's) and its weight on each.
    pub influences: Vec<Influences>,
    /// Each part it is drawn in place of, and the matrix that takes the bind space to the
    /// part's own.
    pub inverse_binds: Vec<(u16, glam::Mat4)>,
    /// For each of [`Self::primitives`], the retail surface it is drawn with, if any, and its
    /// dual-quaternion shares ([`gltf::SkinPrimitive`]).
    pub extras: Vec<PackSkinExtras>,
    /// The GfxObj each part must be drawing for it to fit ([`gltf::Skin`]).
    pub gfxobjs: Vec<(u16, u32)>,
    /// The bones of its own skeleton, when it brings one ([`gltf::Skin::bones`]).
    pub bones: Vec<gltf::SkinBone>,
    /// Its own clips, each by the slot it fills ([`dereth_assets::art_pack::CLIP_SLOTS`]).
    pub clips: Vec<(String, PackClip)>,
    /// Who made it, with what, and under which license.
    pub credit: Credit,
}

/// What a body's primitive adds to its triangles ([`gltf::SkinPrimitive`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PackSkinExtras {
    pub surface: Option<u32>,
    pub tiled: bool,
    pub dqs: Arc<Vec<f32>>,
}

/// One ground material of a pack, its pictures packed for drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct PackGround {
    /// The retail grounds it is drawn for.
    pub grounds: Vec<Ground>,
    /// The base colour, in the display's encoding, with the height in alpha.
    pub albedo: Picture,
    /// The normal's east and north parts (-1..1 as 0..1), in red and green, the base colour's
    /// size.
    pub normal: Picture,
    /// The roughness and the ambient occlusion, in red and green, half the base colour's size.
    pub surface: Picture,
    /// The texels a side of its base color.
    pub side: u32,
    /// The mean of its base color, in the display's encoding: its smallest level.
    pub color: [f32; 4],
    /// How many metres one repeat of the pictures covers.
    pub size: f32,
    /// How strongly the normal picture bends the normal.
    pub normal_scale: f32,
    /// Its detail picture, a fine grain multiplied in at twice its value close by, with its
    /// levels and compressed; grounds naming the same picture share it.
    pub detail: Option<Picture>,
    /// How many meters one repeat of the detail picture covers.
    pub detail_size: f32,
    /// How strongly the detail picture changes the ground: 1 as made, 0 not at all.
    pub detail_strength: f32,
    /// Whether the presentation's own pebbles lie on its grounds.
    pub pebbles: bool,
    /// Laid on the steep slopes of its grounds rather than on their flat ground.
    pub steep: bool,
    /// Who made it, with what, and under which license.
    pub credit: Credit,
}

impl PackGround {
    /// The ground material `entry` drawn with `pictures`: its base colour, normal and surface, as
    /// [`ground`] makes them (`made`), held or read again when asked for.
    fn with_pictures(entry: &ManifestGround, made: &[Image; 3], pictures: [Picture; 3]) -> Self {
        let [albedo, normal, surface] = pictures;
        Self {
            grounds: entry.grounds.clone(),
            albedo,
            normal,
            surface,
            side: made[0].width,
            color: mean_color(&made[0]),
            size: entry.size,
            normal_scale: entry.normal_scale,
            detail: None,
            detail_size: entry.detail_size,
            detail_strength: entry.detail_strength,
            pebbles: entry.pebbles,
            steep: entry.steep,
            credit: entry.credit.clone(),
        }
    }
}

/// The color of `image`'s smallest level, red, green and blue from 0 to 1, with an alpha of 1.
fn mean_color(image: &Image) -> [f32; 4] {
    let (k, level) = (image.levels.len().saturating_sub(1), image.levels.last());
    let texel: Vec<u8> = match (level, image.format) {
        (Some(level), Some(f)) => {
            let (w, h) = ((image.width >> k).max(1), (image.height >> k).max(1));
            dereth_render::block_codec::decode(f, w, h, level)
        }
        (Some(level), None) => level.as_ref().clone(),
        (None, _) => Vec::new(),
    };
    let c = |i: usize| f32::from(*texel.get(i).unwrap_or(&128)) / 255.0;
    [c(0), c(1), c(2), 1.0]
}

/// A ground's detail picture from its file: its own size, with its levels averaged as data (a
/// grain about mid-gray stays mid-gray far off), compressed in BC7.
fn detail_picture(bytes: &[u8], path: &str) -> Result<Image, String> {
    let (w, h, rgba) = images::decode_png(bytes).map_err(|e| format!("{path}: {e}"))?;
    if w == 0 || h == 0 {
        return Err(format!("{path}: an empty picture"));
    }
    Ok(images::compressed(
        images::with_levels(w, h, rgba, false, None),
        images::BlockFormat::Bc7,
    ))
}

/// What a ground material takes where it names no picture: a level height, a flat normal, a
/// rough surface and no occlusion.
const GROUND_DEFAULTS: [u8; 4] = [128, 128, 230, 255];

/// A ground's three pictures from its base colour with the height in alpha (`albedo`), its
/// normal in red and green (`normal`), both `side` texels a side, and its roughness and
/// occlusion in red and green (`surface`), at half that, with their levels and compressed.
///
/// The base colour's smaller levels are averaged in the display's encoding, as retail's ground
/// pictures are, so a material far off takes the tone retail's picture takes there.
fn ground_pictures(side: u32, albedo: Vec<u8>, normal: Vec<u8>, surface: &[u8]) -> [Image; 3] {
    let half = (side / 2).max(1);
    let surface = resampled(side, side, surface, half);
    let albedo = Image {
        srgb: true,
        ..images::with_levels(side, side, albedo, false, None)
    };
    [
        images::compressed(albedo, images::BlockFormat::Bc7),
        images::compressed(
            images::with_levels(side, side, normal, false, None),
            images::BlockFormat::Bc5,
        ),
        images::compressed(
            images::with_levels(half, half, surface, false, None),
            images::BlockFormat::Bc5,
        ),
    ]
}

/// `rgba` (`w` by `h`) resampled to `size` by `size`, wrapping at its edges (a ground picture
/// repeats), each texel the bilinear mix of the four nearest.
fn resampled(w: u32, h: u32, rgba: &[u8], size: u32) -> Vec<u8> {
    if (w, h) == (size, size) {
        return rgba.to_vec();
    }
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let n = size.max(1) as usize;
    let mut out = Vec::with_capacity(n * n * 4);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    // Texel coordinates of pictures far smaller than a float's exact range.
    for y in 0..n {
        let fy = ((y as f32 + 0.5) * h as f32 / n as f32 - 0.5).rem_euclid(h as f32);
        let (y0, ty) = (fy.floor() as usize % h, fy.fract());
        let y1 = (y0 + 1) % h;
        for x in 0..n {
            let fx = ((x as f32 + 0.5) * w as f32 / n as f32 - 0.5).rem_euclid(w as f32);
            let (x0, tx) = (fx.floor() as usize % w, fx.fract());
            let x1 = (x0 + 1) % w;
            for c in 0..4 {
                let at = |xx: usize, yy: usize| f32::from(rgba[(yy * w + xx) * 4 + c]);
                let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * tx;
                let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * tx;
                out.push((top + (bottom - top) * ty + 0.5).clamp(0.0, 255.0) as u8);
            }
        }
    }
    out
}

/// The files of one ground material, as read.
struct GroundFiles {
    base: Vec<u8>,
    normal: Option<Vec<u8>>,
    height: Option<Vec<u8>>,
    roughness: Option<Vec<u8>>,
    occlusion: Option<Vec<u8>>,
}

impl GroundFiles {
    /// The files `entry` names, read through `read`.
    fn read(
        entry: &ManifestGround,
        read: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let base = read(&entry.base_color)?;
        let mut channel = |path: &Option<String>| path.as_deref().map(&mut *read).transpose();
        Ok(Self {
            base,
            normal: channel(&entry.normal)?,
            height: channel(&entry.height)?,
            roughness: channel(&entry.roughness)?,
            occlusion: channel(&entry.occlusion)?,
        })
    }
}

/// The pictures of the ground material `entry` from its `files`, its base color, normal and
/// surface, brought to `size` by `size` texels (its base color's own size when `size` is
/// `None`).
fn ground(
    entry: &ManifestGround,
    files: &GroundFiles,
    size: Option<u32>,
) -> Result<[Image; 3], String> {
    let picture = |bytes: &[u8], path: &str| -> Result<(u32, u32, Vec<u8>), String> {
        images::decode_png(bytes).map_err(|e| format!("{path}: {e}"))
    };
    let (w, h, base) = picture(&files.base, &entry.base_color)?;
    if w == 0 || h == 0 {
        return Err(format!("{}: an empty picture", entry.base_color));
    }
    let side = size.unwrap_or(w.max(h));
    let base = resampled(w, h, &base, side);
    let channel =
        |bytes: &Option<Vec<u8>>, path: &Option<String>| -> Result<Option<Vec<u8>>, String> {
            let (Some(bytes), Some(path)) = (bytes, path) else {
                return Ok(None);
            };
            let (w, h, rgba) = picture(bytes, path)?;
            Ok(Some(resampled(w, h, &rgba, side)))
        };
    let normal = channel(&files.normal, &entry.normal)?;
    let height = channel(&files.height, &entry.height)?;
    let roughness = channel(&files.roughness, &entry.roughness)?;
    let occlusion = channel(&files.occlusion, &entry.occlusion)?;
    let texels = (side as usize) * (side as usize);
    let mut albedo = Vec::with_capacity(texels * 4);
    let mut bent = Vec::with_capacity(texels * 4);
    let mut surface = Vec::with_capacity(texels * 4);
    let red = |p: &Option<Vec<u8>>, i: usize, c: usize, default: u8| {
        p.as_ref().map_or(default, |p| p[i * 4 + c])
    };
    for i in 0..texels {
        albedo.extend([
            base[i * 4],
            base[i * 4 + 1],
            base[i * 4 + 2],
            red(&height, i, 0, GROUND_DEFAULTS[0]),
        ]);
        bent.extend([
            red(&normal, i, 0, GROUND_DEFAULTS[0]),
            red(&normal, i, 1, GROUND_DEFAULTS[1]),
            0,
            255,
        ]);
        surface.extend([
            red(&roughness, i, 0, GROUND_DEFAULTS[2]),
            red(&occlusion, i, 0, GROUND_DEFAULTS[3]),
            0,
            255,
        ]);
    }
    Ok(ground_pictures(side, albedo, bent, &surface))
}

/// The terrain types drawn as water, whose retail pictures keep a wet sheen when the pack has no
/// material for them.
const WATER: [u32; 6] = [16, 17, 18, 19, 20, 22];

/// The world's own ground an art pack's ground is laid with: retail's blend masks, and retail's
/// pictures for the grounds the pack has no material for, each brought to the size of the pack's
/// materials. Read from the files when a pack is set or the ground changes.
#[derive(Debug, Clone, PartialEq)]
pub struct RetailGround {
    /// A number of its own, so a ground read again is told from the one before.
    pub serial: u64,
    /// The masks, each with its id, in the order the cells' layers name them: the red keeps
    /// what lies under a layer (255) or takes the layer (0), compressed in BC4.
    pub masks: Vec<(DataId, Image)>,
    /// Retail's pictures for the grounds the pack has no material for: the grounds each is drawn
    /// for (terrain types, 32 the road), the picture, its repeats across a cell, and a surface
    /// picture of a level, unbent ground (wet for water).
    pub pictures: Vec<RetailPicture>,
    /// Each retail ground's own picture shrunk to [`BROAD_SIZE`] texels a side (terrain types 0 to
    /// 31, then the road), with its repeats across a cell: its patches of light and dark and of
    /// colour, broader than a fifth of a metre, which the pack's materials are laid out in so they
    /// keep the character of the ground they replace.
    pub broad: Vec<(Image, u32)>,
}

/// A retail picture as read: its width, height and texels, and the same with its levels.
type Decoded = (u32, u32, Vec<u8>, Image);

/// The texels a side of a ground's broad picture ([`RetailGround::broad`]).
pub const BROAD_SIZE: u32 = 64;

/// `image`'s level `size` texels wide, as a picture of its own with its smaller levels; a plain
/// grey picture where it has none.
fn broad_level(image: Option<&Image>, size: u32) -> Image {
    let level = image.and_then(|i| {
        let k = i
            .levels
            .iter()
            .position(|l| l.len() == (size as usize) * (size as usize) * 4)?;
        Some(i.levels[k].as_ref().clone())
    });
    let rgba =
        level.unwrap_or_else(|| [128, 128, 128, 255].repeat((size as usize) * (size as usize)));
    images::with_levels(size, size, rgba, true, None)
}

/// One of retail's ground pictures, laid where the pack has no material, in the pictures of a
/// pack's material ([`PackGround`]).
#[derive(Debug, Clone, PartialEq)]
pub struct RetailPicture {
    /// The retail grounds it is drawn for: terrain types, 32 the road.
    pub grounds: Vec<u8>,
    /// The picture, with a level height in alpha.
    pub albedo: Image,
    /// A flat normal.
    pub normal: Image,
    /// Its roughness and no occlusion.
    pub surface: Image,
    /// Its repeats across a cell.
    pub tiling: u32,
}

impl RetailGround {
    /// The ground `pack` is laid with over the texture-merge land surface `tm`, its pictures read
    /// through `picture` (four bytes a texel, red first).
    #[must_use]
    pub fn of(
        tm: &dereth_assets::region::TexMerge,
        pack: &ArtPack,
        picture: &mut dyn FnMut(DataId) -> Option<(u32, u32, Vec<u8>)>,
    ) -> Self {
        use dereth_terrain::consts::ROAD_TERRAIN_TYPE;
        use dereth_terrain::land::merge::get_terrain_tex;
        let mut masks: Vec<(DataId, Image)> = Vec::new();
        for m in tm
            .corner_terrain_maps
            .iter()
            .chain(&tm.side_terrain_maps)
            .chain(&tm.road_maps)
        {
            if masks.iter().any(|(id, _)| *id == m.tex_gid) {
                continue;
            }
            if let Some((w, h, rgba)) = picture(m.tex_gid) {
                let alpha = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|t| [t[3], 0, 0, 255])
                    .collect();
                masks.push((
                    m.tex_gid,
                    images::compressed(
                        images::with_levels(w, h, alpha, false, None),
                        images::BlockFormat::Bc4,
                    ),
                ));
            }
        }
        let size = pack.grounds.first().map_or(512, |g| g.side);
        // Each retail picture once, decoded with its levels.
        let mut decoded: Vec<(DataId, Option<Decoded>)> = Vec::new();
        let mut broad = Vec::with_capacity(33);
        for g in 0..=ROAD_TERRAIN_TYPE {
            let desc = get_terrain_tex(tm, g);
            let got = desc.and_then(|d| {
                if !decoded.iter().any(|(id, _)| *id == d.tex_gid) {
                    let p = picture(d.tex_gid).map(|(w, h, rgba)| {
                        let i = images::with_levels(w, h, rgba.clone(), true, None);
                        (w, h, rgba, i)
                    });
                    decoded.push((d.tex_gid, p));
                }
                decoded
                    .iter()
                    .find(|(id, _)| *id == d.tex_gid)
                    .and_then(|(_, p)| p.as_ref())
            });
            broad.push((
                broad_level(got.map(|(_, _, _, i)| i), BROAD_SIZE),
                desc.map_or(1, |d| d.tex_tiling.max(1)),
            ));
        }
        // Each picture the pack has no material for, once, with the grounds it is drawn for and
        // whether the first of them is water.
        let mut wanted: Vec<(DataId, Vec<u8>, u32, bool)> = Vec::new();
        for g in 0..=ROAD_TERRAIN_TYPE {
            let ground = if g == ROAD_TERRAIN_TYPE {
                Ground::Road
            } else {
                // LINT-OK: a terrain type, 0 to 31.
                #[allow(clippy::cast_possible_truncation)]
                Ground::Type(g as u8)
            };
            if pack.ground(ground).is_some() {
                continue;
            }
            let Some(desc) = get_terrain_tex(tm, g) else {
                continue;
            };
            // LINT-OK: a terrain type or the road, 0 to 32.
            #[allow(clippy::cast_possible_truncation)]
            let number = g as u8;
            if let Some((_, grounds, _, _)) = wanted.iter_mut().find(|(id, ..)| *id == desc.tex_gid)
            {
                grounds.push(number);
                continue;
            }
            wanted.push((
                desc.tex_gid,
                vec![number],
                desc.tex_tiling.max(1),
                WATER.contains(&g),
            ));
        }
        let pictures = images::par_map(wanted, &|(id, grounds, tiling, water)| {
            let (w, h, rgba, _) = decoded
                .iter()
                .find(|(d, _)| *d == id)
                .and_then(|(_, p)| p.as_ref())?;
            let mut albedo = resampled(*w, *h, rgba, size);
            for t in albedo.as_chunks_mut::<4>().0 {
                t[3] = 128;
            }
            let roughness = if water { 100 } else { 220 };
            let texels = (size as usize) * (size as usize);
            let flat = [128, 128, 0, 255].repeat(texels);
            let surface = [roughness, 255, 0, 255].repeat(texels);
            let [albedo, normal, surface] = ground_pictures(size, albedo, flat, &surface);
            Some(RetailPicture {
                grounds,
                albedo,
                normal,
                surface,
                tiling,
            })
        });
        Self {
            serial: next_serial(),
            masks,
            pictures: pictures.into_iter().flatten().collect(),
            broad,
        }
    }

    /// The index the cells' layers name mask `id` by.
    #[must_use]
    pub fn mask(&self, id: DataId) -> Option<u8> {
        self.masks
            .iter()
            .position(|(m, _)| *m == id)
            .and_then(|i| u8::try_from(i).ok())
    }
}

/// An open art pack: its models, and its pictures, held where they were made from files handed to
/// [`ArtPack::open`] and otherwise read from the pack each time they are asked for
/// ([`Picture`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ArtPack {
    /// The pack's name.
    pub name: String,
    /// A number of its own, so a pack opened again is told from the one before.
    pub serial: u64,
    /// The hash of its manifest and every file it read, so a report names exactly this pack.
    pub hash: String,
    /// The models that read.
    pub models: Vec<PackModel>,
    /// The bodies that read.
    pub skins: Vec<PackSkin>,
    /// The weenies (class ids) whose objects keep their own parts, whatever bodies it has.
    pub keep: std::collections::BTreeSet<u32>,
    /// Whether an object that has held a launcher keeps its own parts.
    pub keep_launchers: bool,
    /// The pictures the materials name.
    pub images: Vec<Picture>,
    /// Where each of [`Self::images`] was made from, in their order.
    pub image_sources: Vec<ImageSource>,
    /// The ground materials that read, all their pictures one size.
    pub grounds: Vec<PackGround>,
    /// The materials for retail pictures that read.
    pub materials: Vec<TextureMaterial>,
    /// The ground cover whose model read: where each grows and how thickly, its model in
    /// [`Self::models`] under its id.
    pub covers: Vec<ManifestCover>,
    /// What would not read, a line each.
    pub problems: Vec<String>,
    /// How the pack says its art wants to be lit: its manifest's `[lighting]` section, as the
    /// text of a look file.
    pub lighting: Option<String>,
    /// The lands it is made for, and so drawn on: its manifest's; for a stack, those every pack
    /// of it is made for.
    pub lands: Vec<Land>,
}

/// Where one of a pack's pictures was made from: its file, whether it holds colour in the
/// display's encoding, the alpha a cut-out picture is cut at, whether it is a level of
/// pictures of a model seen from round it, and the folder of the pack it is in, when that pack
/// was opened from a folder.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageSource {
    pub path: String,
    pub srgb: bool,
    pub cutoff: Option<f32>,
    pub views: bool,
    pub folder: Option<PathBuf>,
}

/// Why a pack could not be opened at all, as a sentence.
pub type OpenError = String;

/// A picture of a pack's models, to be made from its file or read as packed.
struct PendingPicture {
    path: String,
    /// The file's bytes, read to make the picture from; none where it is read as packed.
    bytes: Option<Vec<u8>>,
    srgb: bool,
    cutoff: Option<f32>,
    /// A picture of a level of pictures of its model seen from round it.
    views: bool,
}

impl PendingPicture {
    /// What a packed pack keeps the picture under.
    fn key(&self) -> String {
        packed::model_key(&self.path, self.srgb, self.cutoff, self.views)
    }

    /// The picture made from its file's `bytes`: decoded, stretched to whole blocks, given its
    /// levels and compressed.
    fn make(&self, bytes: &[u8]) -> Result<Image, String> {
        let (w, h, rgba) = images::decode_png(bytes).map_err(|e| format!("{}: {e}", self.path))?;
        let (w, h, rgba) = images::to_whole_blocks(w, h, rgba);
        let levels = if self.views {
            images::with_view_levels(w, h, rgba, self.srgb)
        } else {
            images::with_levels(w, h, rgba, self.srgb, self.cutoff)
        };
        Ok(images::compressed(levels, images::BlockFormat::Bc7))
    }
}

/// Where an opening pack's pictures come from.
#[derive(Clone, Copy)]
enum Pictures<'a> {
    /// Made from the files they are made from, as those are read, and held.
    Made,
    /// Made from the files of the folder, as those are read, and made again from them each time
    /// one is asked for.
    Folder(&'a Path),
    /// Read from a packed file, as they were made when it was packed, each time one is asked
    /// for.
    Packed(&'a Arc<packed::PackedFile>),
}

impl Pictures<'_> {
    /// Whether the pictures are made from files as the pack opens.
    fn made(self) -> bool {
        !matches!(self, Self::Packed(_))
    }
}

/// The file at `path` in the folder `dir`, for a picture made again from it.
fn folder_file(dir: &Path, path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(dir.join(path)).map_err(|e| format!("{path}: {e}"))
}

/// What names a picture read from where `pictures` says, under the packed key `key`: the pack's
/// file or folder, and the key.
fn picture_name(pictures: Pictures<'_>, key: &str) -> String {
    match pictures {
        Pictures::Made => key.to_owned(),
        Pictures::Folder(dir) => format!("{}#{key}", dir.display()),
        Pictures::Packed(file) => format!("{}#{key}", file.name()),
    }
}

/// What opening a pack read and made, kept while it is packed into one file.
#[derive(Default)]
struct Recording {
    /// Every file read for itself (the manifest, the models and their buffers), by path.
    files: BTreeMap<String, Vec<u8>>,
    /// Every picture made, by what a packed pack keeps it under.
    pictures: BTreeMap<String, Vec<Image>>,
}

/// What an opening pack reads its files through: each hashed as it is read, and the files read
/// for themselves kept while the pack is packed.
struct Reader<'r> {
    read: &'r mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
    hash: dereth_client_runtime::report::ContentHash,
    kept: Option<BTreeMap<String, Vec<u8>>>,
}

impl Reader<'_> {
    /// The file at `path`, read for itself: a model or one of its buffers.
    fn file(&mut self, path: &str) -> Result<Vec<u8>, String> {
        let bytes = self.for_picture(path)?;
        if let Some(kept) = self.kept.as_mut() {
            kept.insert(path.to_owned(), bytes.clone());
        }
        Ok(bytes)
    }

    /// The file at `path`, read to make a picture from.
    fn for_picture(&mut self, path: &str) -> Result<Vec<u8>, String> {
        let bytes = (self.read)(path)?;
        self.hash.part(path, &bytes);
        Ok(bytes)
    }
}

/// The next pack's serial.
fn next_serial() -> u64 {
    static SERIAL: AtomicU64 = AtomicU64::new(1);
    SERIAL.fetch_add(1, Ordering::Relaxed)
}

/// A sphere holding every vertex of `lods`.
fn bounds(lods: &[PackLod]) -> ([f32; 3], f32) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let positions = || {
        lods.iter()
            .flat_map(|l| &l.primitives)
            .flat_map(|p| p.vertices.as_chunks::<VERTEX_FLOATS>().0.iter())
    };
    for v in positions() {
        for c in 0..3 {
            lo[c] = lo[c].min(v[c]);
            hi[c] = hi[c].max(v[c]);
        }
    }
    if lo[0] > hi[0] {
        return ([0.0; 3], 0.0);
    }
    let centre = [0, 1, 2].map(|c| (lo[c] + hi[c]) * 0.5);
    let radius = positions()
        .map(|v| {
            let d = [0, 1, 2].map(|c| v[c] - centre[c]);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .fold(0.0f32, f32::max);
    (centre, radius)
}

/// Leave in each manifest of a stack, bottom first, only what no manifest above it claims: a model
/// for an object one above has a model for, a ground (flat or steep) one above has a material for,
/// a retail picture one above has a material for, a cover whose model one above grows, a body for
/// a setup one above has a body for. A material left with no ground or picture is taken out
/// whole. `[lighting]` is kept whole in each, to be
/// merged key by key ([`merged_lighting`]).
pub fn keep_winners(manifests: &mut [ArtPackManifest]) {
    let mut models: HashSet<DataId> = HashSet::new();
    let mut grounds: HashSet<(bool, Ground)> = HashSet::new();
    let mut textures: HashSet<DataId> = HashSet::new();
    let mut setups: HashSet<DataId> = HashSet::new();
    for m in manifests.iter_mut().rev() {
        m.skins.retain(|k| !setups.contains(&k.setup));
        setups.extend(m.skins.iter().map(|k| k.setup));
        m.models.retain(|model| !models.contains(&model.id));
        models.extend(m.models.iter().map(|model| model.id));
        let kept: HashSet<DataId> = m.models.iter().map(|model| model.id).collect();
        m.covers.retain(|c| kept.contains(&c.id));
        for g in &mut m.grounds {
            let steep = g.steep;
            g.grounds.retain(|k| !grounds.contains(&(steep, *k)));
        }
        m.grounds.retain(|g| !g.grounds.is_empty());
        grounds.extend(
            m.grounds
                .iter()
                .flat_map(|g| g.grounds.iter().map(move |k| (g.steep, *k))),
        );
        for material in &mut m.materials {
            material.textures.retain(|t| !textures.contains(t));
        }
        m.materials.retain(|material| !material.textures.is_empty());
        textures.extend(
            m.materials
                .iter()
                .flat_map(|material| material.textures.iter().copied()),
        );
    }
}

/// The lighting of a stack: `above`'s keys over `below`'s, table within table, so a pack that
/// names only the rainy fog keeps the rest of the one below. Either alone is taken as it is; text
/// that does not read as a table gives way to the other.
#[must_use]
pub fn merged_lighting(below: Option<String>, above: Option<String>) -> Option<String> {
    fn over(into: &mut toml::Table, from: toml::Table) {
        for (k, v) in from {
            match (into.get_mut(&k), v) {
                (Some(toml::Value::Table(i)), toml::Value::Table(f)) => over(i, f),
                (_, v) => {
                    into.insert(k, v);
                }
            }
        }
    }
    match (below, above) {
        (None, one) | (one, None) => one,
        (Some(below), Some(above)) => {
            match (below.parse::<toml::Table>(), above.parse::<toml::Table>()) {
                (Ok(mut b), Ok(a)) => {
                    over(&mut b, a);
                    Some(b.to_string())
                }
                (Err(_), _) => Some(above),
                (Ok(_), Err(_)) => Some(below),
            }
        }
    }
}

impl ArtPack {
    /// The pack at `path`: the folder of one ([`Self::open_dir`]), or the file it was packed into
    /// ([`Self::open_packed`]).
    ///
    /// # Errors
    /// As theirs.
    pub fn open_path(path: &Path) -> Result<Self, OpenError> {
        if path.is_dir() {
            Self::open_dir(path)
        } else {
            Self::open_packed(path)
        }
    }

    /// The manifest of the pack at `path`, a folder or the file it was packed into, read alone:
    /// whether it is a pack, without opening it.
    ///
    /// # Errors
    /// No manifest reads there, or the file is not a packed pack ([`Self::open_packed`]).
    pub fn manifest_at(path: &Path) -> Result<ArtPackManifest, OpenError> {
        let text = if path.is_dir() {
            let at = path.join(MANIFEST_FILE);
            std::fs::read_to_string(&at).map_err(|e| format!("{}: {e}", at.display()))?
        } else {
            let file = packed::PackedFile::open(path)?;
            String::from_utf8(file.file(MANIFEST_FILE)?)
                .map_err(|_| format!("{}: its manifest is not text", file.name()))?
        };
        ArtPackManifest::parse(&text).map_err(|e| e.to_string())
    }

    /// The pack packed into the file at `path` ([`packed`]).
    ///
    /// # Errors
    /// The file is not a packed pack, was packed for another layout or manifest format, or is
    /// damaged: a record read as it opens (its manifest, its models' files and its grounds'
    /// pictures) that will not read, or is not the bytes it was packed with. A damaged pack is
    /// refused whole.
    pub fn open_packed(path: &Path) -> Result<Self, OpenError> {
        Self::from_packed(&Arc::new(packed::PackedFile::open(path)?))
    }

    /// The pack in the packed file `file`, opened as [`Self::open`] opens a folder's, its
    /// pictures read as they were made when it was packed, each time one is asked for.
    ///
    /// # Errors
    /// As [`Self::open_packed`].
    pub fn from_packed(file: &Arc<packed::PackedFile>) -> Result<Self, OpenError> {
        let manifest = String::from_utf8(file.file(MANIFEST_FILE)?)
            .map_err(|_| format!("{}: its manifest is not text", file.name()))?;
        let pack = Self::open_from(
            &manifest,
            &mut |path| file.file(path),
            Pictures::Packed(file),
            None,
        );
        match file.damage() {
            Some(e) => Err(e),
            None => pack,
        }
    }

    /// The pack in the folder `dir`.
    ///
    /// # Errors
    /// The manifest will not read, or names no model that reads.
    pub fn open_dir(dir: &Path) -> Result<Self, OpenError> {
        let manifest = std::fs::read_to_string(dir.join(MANIFEST_FILE))
            .map_err(|e| format!("{}: {e}", dir.join(MANIFEST_FILE).display()))?;
        let parsed = ArtPackManifest::parse(&manifest).map_err(|e| e.to_string())?;
        Self::open_dir_with(dir, &manifest, parsed)
    }

    /// The pack in the folder `dir`, whose manifest's text is `text`, opened as `manifest` says.
    fn open_dir_with(dir: &Path, text: &str, manifest: ArtPackManifest) -> Result<Self, OpenError> {
        let mut pack = Self::open_manifest(
            text,
            manifest,
            &mut |path| folder_file(dir, path),
            Pictures::Folder(dir),
            None,
        )?;
        for s in &mut pack.image_sources {
            s.folder = Some(dir.to_path_buf());
        }
        Ok(pack)
    }

    /// The packed pack in `file`, whose manifest's text is `text`, opened as `manifest` says.
    fn open_packed_with(
        file: &Arc<packed::PackedFile>,
        text: &str,
        manifest: ArtPackManifest,
    ) -> Result<Self, OpenError> {
        let pack = Self::open_manifest(
            text,
            manifest,
            &mut |path| file.file(path),
            Pictures::Packed(file),
            None,
        );
        match file.damage() {
            Some(e) => Err(e),
            None => pack,
        }
    }

    /// The packs at `paths`, bottom first, opened as one ([`Self::open_path`] for one alone):
    /// each pack's manifest read, what a pack above it claims taken out of it ([`keep_winners`]),
    /// and each opened with what is left. The pack's pictures, models, grounds and materials are
    /// all of theirs; its lighting is theirs merged key by key, a later pack's winning; its name
    /// is theirs, joined; its hash is a hash of theirs, in order; and it is made for the lands
    /// every one of them is. A pack that will not open is said among the problems and left out,
    /// and the others are opened.
    ///
    /// # Errors
    /// No pack of the stack would open, or none was named.
    pub fn open_stack(paths: &[PathBuf]) -> Result<Self, OpenError> {
        if let [one] = paths {
            return Self::open_path(one);
        }
        /// Where one pack of the stack is read from.
        enum Layer {
            Folder(PathBuf),
            Packed(Arc<packed::PackedFile>),
        }
        let mut problems = Vec::new();
        let mut layers: Vec<(Layer, String)> = Vec::new();
        let mut manifests: Vec<ArtPackManifest> = Vec::new();
        for path in paths {
            let read = (|| -> Result<(Layer, String, ArtPackManifest), String> {
                let (layer, text) = if path.is_dir() {
                    let at = path.join(MANIFEST_FILE);
                    let text = std::fs::read_to_string(&at)
                        .map_err(|e| format!("{}: {e}", at.display()))?;
                    (Layer::Folder(path.clone()), text)
                } else {
                    let file = packed::PackedFile::open(path)?;
                    let text = String::from_utf8(file.file(MANIFEST_FILE)?)
                        .map_err(|_| "its manifest is not text".to_owned())?;
                    (Layer::Packed(Arc::new(file)), text)
                };
                let manifest = ArtPackManifest::parse(&text).map_err(|e| e.to_string())?;
                Ok((layer, text, manifest))
            })();
            match read {
                Ok((layer, text, manifest)) => {
                    layers.push((layer, text));
                    manifests.push(manifest);
                }
                Err(e) => problems.push(format!("{}: {e}", path.display())),
            }
        }
        keep_winners(&mut manifests);
        let mut opened = Vec::with_capacity(layers.len());
        for ((layer, text), manifest) in layers.into_iter().zip(manifests) {
            let (pack, at) = match &layer {
                Layer::Folder(dir) => (Self::open_dir_with(dir, &text, manifest), dir.clone()),
                Layer::Packed(file) => (
                    Self::open_packed_with(file, &text, manifest),
                    PathBuf::from(file.name()),
                ),
            };
            match pack {
                Ok(pack) => opened.push(pack),
                Err(e) => problems.push(format!("{}: {e}", at.display())),
            }
        }
        if opened.is_empty() {
            return Err(if problems.is_empty() {
                "no art pack was named".to_owned()
            } else {
                format!("no art pack would open: {}", problems.join("; "))
            });
        }
        Ok(Self::merged(opened, problems))
    }

    /// The packs `opened`, bottom first, as one: every model's pictures numbered after the packs'
    /// before it, each pack's problems said under its name after `problems`.
    fn merged(opened: Vec<Self>, mut problems: Vec<String>) -> Self {
        let mut hash = dereth_client_runtime::report::ContentHash::new();
        let mut names = Vec::with_capacity(opened.len());
        let mut out = Self {
            name: String::new(),
            serial: next_serial(),
            hash: String::new(),
            models: Vec::new(),
            images: Vec::new(),
            image_sources: Vec::new(),
            grounds: Vec::new(),
            materials: Vec::new(),
            covers: Vec::new(),
            problems: Vec::new(),
            lighting: None,
            skins: Vec::new(),
            keep: std::collections::BTreeSet::new(),
            keep_launchers: false,
            lands: Land::ALL.to_vec(),
        };
        for pack in opened {
            out.lands.retain(|l| pack.lands.contains(l));
            hash.part("pack", pack.hash.as_bytes());
            let base = u32::try_from(out.images.len()).unwrap_or(u32::MAX);
            for mut model in pack.models {
                for p in model.lods.iter_mut().flat_map(|l| &mut l.primitives) {
                    let m = &mut p.material;
                    for i in [
                        &mut m.base_color_image,
                        &mut m.normal_image,
                        &mut m.metal_rough_image,
                        &mut m.occlusion_image,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        *i = i.saturating_add(base);
                    }
                }
                out.models.push(model);
            }
            // A body's pictures are numbered as the models' are.
            for mut skin in pack.skins {
                for p in &mut skin.primitives {
                    let m = &mut p.material;
                    for i in [
                        &mut m.base_color_image,
                        &mut m.normal_image,
                        &mut m.metal_rough_image,
                        &mut m.occlusion_image,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        *i = i.saturating_add(base);
                    }
                }
                out.skins.push(skin);
            }
            out.images.extend(pack.images);
            out.image_sources.extend(pack.image_sources);
            out.grounds.extend(pack.grounds);
            out.materials.extend(pack.materials);
            out.covers.extend(pack.covers);
            out.keep.extend(pack.keep);
            out.keep_launchers |= pack.keep_launchers;
            problems.extend(pack.problems.iter().map(|e| format!("{}: {e}", pack.name)));
            out.lighting = merged_lighting(out.lighting.take(), pack.lighting);
            names.push(pack.name);
        }
        out.name = names.join(" + ");
        out.hash = hash.finish();
        out.problems = problems;
        out
    }

    /// The pack whose manifest is `manifest`, every file it names read through `read` by its
    /// path relative to the pack.
    ///
    /// # Errors
    /// The manifest will not read, or names no model that reads.
    pub fn open(
        manifest: &str,
        read_file: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Self, OpenError> {
        Self::open_from(manifest, read_file, Pictures::Made, None)
    }

    /// The pack whose manifest is `manifest_text`, its files read through `read_file` and its
    /// pictures made or read as `pictures` says; what it read and made kept in `recording`.
    fn open_from(
        manifest_text: &str,
        read_file: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
        pictures: Pictures<'_>,
        recording: Option<&mut Recording>,
    ) -> Result<Self, OpenError> {
        let manifest = ArtPackManifest::parse(manifest_text).map_err(|e| e.to_string())?;
        Self::open_manifest(manifest_text, manifest, read_file, pictures, recording)
    }

    /// The pack whose manifest's text is `manifest_text`, opened as `manifest` says (the text's
    /// own, or what of it a stack leaves to it): its files read through `read_file` and its
    /// pictures made or read as `pictures` says; what it read and made kept in `recording`.
    fn open_manifest(
        manifest_text: &str,
        manifest: ArtPackManifest,
        read_file: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
        pictures: Pictures<'_>,
        mut recording: Option<&mut Recording>,
    ) -> Result<Self, OpenError> {
        // Every file read is hashed as it is read, after the manifest.
        let mut reader = Reader {
            read: read_file,
            hash: dereth_client_runtime::report::ContentHash::new(),
            kept: recording.is_some().then(BTreeMap::new),
        };
        reader.hash.part(MANIFEST_FILE, manifest_text.as_bytes());
        if let Some(kept) = reader.kept.as_mut() {
            kept.insert(MANIFEST_FILE.to_owned(), manifest_text.as_bytes().to_vec());
        }
        let mut problems = Vec::new();
        let mut models = Vec::new();
        // Each picture once, by path and whether it holds colour, read here and made below.
        let mut pending: Vec<PendingPicture> = Vec::new();
        let mut by_path: HashMap<(String, bool, bool), u32> = HashMap::new();
        for entry in &manifest.models {
            let label = gltf::label(entry.id);
            let mut lods = Vec::with_capacity(entry.lods.len());
            let mut failed = None;
            for lod in &entry.lods {
                let read_model = reader
                    .file(&lod.file)
                    .and_then(|json| gltf::decode(&json, &lod.file, &mut |p| reader.file(p)));
                match read_model {
                    Ok(primitives) => lods.push((lod, primitives)),
                    Err(e) => {
                        failed = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = failed {
                problems.push(format!("{label}: {e}"));
                continue;
            }
            let mut picture = |path: &Option<String>,
                               srgb: bool,
                               cutoff: Option<f32>,
                               views: bool|
             -> Result<Option<u32>, String> {
                let Some(path) = path else {
                    return Ok(None);
                };
                if let Some(i) = by_path.get(&(path.clone(), srgb, views)) {
                    return Ok(Some(*i));
                }
                let bytes = if pictures.made() {
                    Some(reader.for_picture(path)?)
                } else {
                    None
                };
                let i = u32::try_from(pending.len()).map_err(|_| "too many pictures".to_owned())?;
                pending.push(PendingPicture {
                    path: path.clone(),
                    bytes,
                    srgb,
                    cutoff,
                    views,
                });
                by_path.insert((path.clone(), srgb, views), i);
                Ok(Some(i))
            };
            let mut built = Vec::with_capacity(lods.len());
            let mut broken = None;
            for (lod, primitives) in lods {
                let mut parts = Vec::with_capacity(primitives.len());
                let views = lod.views.is_some();
                for p in primitives {
                    let m = &p.material;
                    let material = (|| -> Result<PackMaterial, String> {
                        Ok(PackMaterial {
                            base_color: m.base_color,
                            base_color_image: picture(
                                &m.base_color_image,
                                true,
                                m.alpha_cutoff,
                                views,
                            )?,
                            normal_image: picture(&m.normal_image, false, None, views)?,
                            normal_scale: m.normal_scale,
                            metal_rough_image: picture(&m.metal_rough_image, false, None, views)?,
                            metallic: m.metallic,
                            roughness: m.roughness,
                            occlusion_image: picture(&m.occlusion_image, false, None, views)?,
                            occlusion_strength: m.occlusion_strength,
                            alpha_cutoff: m.alpha_cutoff,
                            double_sided: m.double_sided,
                        })
                    })();
                    match material {
                        Ok(material) => parts.push(PackPrimitive {
                            vertices: Arc::new(p.vertices),
                            indices: Arc::new(p.indices),
                            material,
                        }),
                        Err(e) => {
                            broken = Some(e);
                            break;
                        }
                    }
                }
                if broken.is_some() {
                    break;
                }
                built.push(PackLod {
                    distance: lod.distance.unwrap_or(f32::INFINITY),
                    primitives: parts,
                    views: lod.views,
                    shadows_only: lod.shadows_only,
                });
            }
            if let Some(e) = broken {
                problems.push(format!("{label}: {e}"));
                continue;
            }
            models.push(PackModel {
                id: entry.id,
                foliage: entry.foliage,
                category: entry.category,
                bounds: bounds(&built),
                lods: built,
                credit: entry.credit.clone(),
            });
        }
        // The bodies, their pictures named as the models' are.
        let mut skins: Vec<PackSkin> = Vec::new();
        for entry in &manifest.skins {
            let label = gltf::label(entry.setup);
            let read_skin = reader
                .file(&entry.file)
                .and_then(|json| gltf::decode_skin(&json, &entry.file, &mut |p| reader.file(p)));
            let skin = match read_skin {
                Ok(s) => s,
                Err(e) => {
                    problems.push(format!("{label}: {e}"));
                    continue;
                }
            };
            let mut picture = |path: &Option<String>,
                               srgb: bool,
                               cutoff: Option<f32>|
             -> Result<Option<u32>, String> {
                let Some(path) = path else {
                    return Ok(None);
                };
                if let Some(i) = by_path.get(&(path.clone(), srgb, false)) {
                    return Ok(Some(*i));
                }
                let bytes = if pictures.made() {
                    Some(reader.for_picture(path)?)
                } else {
                    None
                };
                let i = u32::try_from(pending.len()).map_err(|_| "too many pictures".to_owned())?;
                pending.push(PendingPicture {
                    path: path.clone(),
                    bytes,
                    srgb,
                    cutoff,
                    views: false,
                });
                by_path.insert((path.clone(), srgb, false), i);
                Ok(Some(i))
            };
            let mut primitives = Vec::with_capacity(skin.primitives.len());
            let mut influences = Vec::with_capacity(skin.primitives.len());
            let mut extras = Vec::with_capacity(skin.primitives.len());
            let mut broken = None;
            for sp in skin.primitives {
                let m = &sp.primitive.material;
                let material = (|| -> Result<PackMaterial, String> {
                    Ok(PackMaterial {
                        base_color: m.base_color,
                        base_color_image: picture(&m.base_color_image, true, m.alpha_cutoff)?,
                        normal_image: picture(&m.normal_image, false, None)?,
                        normal_scale: m.normal_scale,
                        metal_rough_image: picture(&m.metal_rough_image, false, None)?,
                        metallic: m.metallic,
                        roughness: m.roughness,
                        occlusion_image: picture(&m.occlusion_image, false, None)?,
                        occlusion_strength: m.occlusion_strength,
                        alpha_cutoff: m.alpha_cutoff,
                        double_sided: m.double_sided,
                    })
                })();
                match material {
                    Ok(material) => {
                        primitives.push(PackPrimitive {
                            vertices: Arc::new(sp.primitive.vertices),
                            indices: Arc::new(sp.primitive.indices),
                            material,
                        });
                        influences.push((Arc::new(sp.parts), Arc::new(sp.weights)));
                        extras.push(PackSkinExtras {
                            surface: sp.surface,
                            tiled: sp.tiled,
                            dqs: Arc::new(sp.dqs),
                        });
                    }
                    Err(e) => {
                        broken = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = broken {
                problems.push(format!("{label}: {e}"));
                continue;
            }
            let clip_named = |name: &str| {
                skin.clips
                    .iter()
                    .find(|c| c.name == name)
                    .map(|c| PackClip {
                        steps: Arc::new(c.steps.clone()),
                        scales: Arc::new(c.scales.clone()),
                        seconds: c.seconds,
                        stride: c.stride,
                        hit: c.hit,
                    })
            };
            let mut clips = Vec::with_capacity(entry.clips.len());
            for (slot, name) in &entry.clips {
                match clip_named(name) {
                    Some(c) => clips.push((slot.clone(), c)),
                    None => problems.push(format!(
                        "{label}: {} has no animation {name:?} for {slot}",
                        entry.file
                    )),
                }
            }
            // Clips listed by animation, as packs once named them, are not played: a body plays
            // only what its slots name.
            if !entry.by_animation.is_empty() {
                problems.push(format!(
                    "{label}: {} lists {} clips by animation, which are not played: name them by slot",
                    entry.file,
                    entry.by_animation.len()
                ));
            }
            skins.push(PackSkin {
                setup: entry.setup,
                palettes: entry.palettes.iter().map(|p| p.0).collect(),
                primitives,
                influences,
                inverse_binds: skin.inverse_binds,
                extras,
                gfxobjs: skin.gfxobjs,
                bones: skin.bones,
                clips,
                credit: entry.credit.clone(),
            });
        }
        // The pictures made (decoded, given their levels and compressed) or read as packed, on
        // every thread at once; a model whose picture will not make is left out.
        let keys: Vec<String> = match recording {
            Some(_) => pending.iter().map(PendingPicture::key).collect(),
            None => Vec::new(),
        };
        let image_sources: Vec<ImageSource> = pending
            .iter()
            .map(|p| ImageSource {
                path: p.path.clone(),
                srgb: p.srgb,
                cutoff: p.cutoff,
                views: p.views,
                folder: None,
            })
            .collect();
        // A packed pack's pictures are not read as it opens: only that it holds each.
        let decoded = images::par_map(pending, &|p| match (pictures, &p.bytes) {
            (Pictures::Packed(file), _) => {
                let key = p.key();
                if file.holds_pictures(&key) {
                    Ok(None)
                } else {
                    Err(format!("{key}: not in {}", file.name()))
                }
            }
            (_, Some(bytes)) => p.make(bytes).map(Some),
            (_, None) => Err(format!("{}: not read", p.path)),
        });
        if let Some(r) = recording.as_deref_mut() {
            for (key, made) in keys.into_iter().zip(&decoded) {
                if let Ok(Some(image)) = made {
                    r.pictures.insert(key, vec![image.clone()]);
                }
            }
        }
        let failed: HashMap<u32, String> = (0u32..)
            .zip(&decoded)
            .filter_map(|(i, d)| d.as_ref().err().map(|e| (i, e.clone())))
            .collect();
        models.retain(|m: &PackModel| {
            let Some(e) = m
                .lods
                .iter()
                .flat_map(|l| &l.primitives)
                .flat_map(|p| {
                    let m = &p.material;
                    [
                        m.base_color_image,
                        m.normal_image,
                        m.metal_rough_image,
                        m.occlusion_image,
                    ]
                })
                .flatten()
                .find_map(|i| failed.get(&i))
            else {
                return true;
            };
            problems.push(format!("{}: {e}", gltf::label(m.id)));
            false
        });
        skins.retain(|k: &PackSkin| {
            let Some(e) = k
                .primitives
                .iter()
                .flat_map(|p| {
                    let m = &p.material;
                    [
                        m.base_color_image,
                        m.normal_image,
                        m.metal_rough_image,
                        m.occlusion_image,
                    ]
                })
                .flatten()
                .find_map(|i| failed.get(&i))
            else {
                return true;
            };
            problems.push(format!("{}: {e}", gltf::label(k.setup)));
            false
        });
        let images: Vec<Picture> = decoded
            .into_iter()
            .zip(&image_sources)
            .map(|(d, s)| {
                let key = packed::model_key(&s.path, s.srgb, s.cutoff, s.views);
                let name = picture_name(pictures, &key);
                match (pictures, d) {
                    (Pictures::Made, Ok(Some(image))) => Picture::held(image),
                    (Pictures::Folder(dir), Ok(Some(_))) => {
                        let (dir, s) = (dir.to_path_buf(), s.clone());
                        Picture::asked(
                            &name,
                            0,
                            Arc::new(move |_| {
                                let bytes = folder_file(&dir, &s.path)?;
                                PendingPicture {
                                    path: s.path.clone(),
                                    bytes: None,
                                    srgb: s.srgb,
                                    cutoff: s.cutoff,
                                    views: s.views,
                                }
                                .make(&bytes)
                            }),
                        )
                    }
                    (Pictures::Packed(file), Ok(_)) => Picture::asked(&name, 0, file.source(&key)),
                    _ => Picture::held(images::with_levels(1, 1, vec![0; 4], false, None)),
                }
            })
            .collect();
        if models.is_empty() && !manifest.models.is_empty() {
            return Err(format!(
                "no model of the pack would read: {}",
                problems.join("; ")
            ));
        }
        // Every ground at the first one's size, so they are drawn from one array: the files read
        // here, the pictures made on every thread at once (or read as packed, for their size and
        // color, and let go).
        let (made, side): (Vec<(&ManifestGround, Made3)>, _) = match pictures {
            Pictures::Made | Pictures::Folder(_) => {
                let files: Vec<(&ManifestGround, Result<GroundFiles, String>)> = manifest
                    .grounds
                    .iter()
                    .map(|entry| {
                        let files = GroundFiles::read(entry, &mut |p| reader.for_picture(p));
                        (entry, files)
                    })
                    .collect();
                let side = files.iter().find_map(|(_, f)| {
                    let (w, h) = images::png_size(&f.as_ref().ok()?.base).ok()?;
                    Some(w.max(h))
                });
                let made = images::par_map(files, &|(entry, f)| {
                    (entry, f.and_then(|f| ground(entry, &f, side)))
                });
                (made, side)
            }
            Pictures::Packed(file) => {
                let made = images::par_map(manifest.grounds.iter().collect(), &|entry| {
                    (entry, file.three(&packed::ground_key(entry)))
                });
                (made, None)
            }
        };
        if let Some(r) = recording.as_deref_mut() {
            for (entry, g) in &made {
                if let Ok(g) = g {
                    r.pictures.insert(packed::ground_key(entry), g.to_vec());
                }
            }
        }
        // Each detail picture once, however many grounds name it.
        let detail_paths: Vec<&str> = {
            let mut seen = HashSet::new();
            made.iter()
                .filter(|(_, g)| g.is_ok())
                .filter_map(|(entry, _)| entry.detail.as_deref())
                .filter(|p| seen.insert(*p))
                .collect()
        };
        let details: HashMap<&str, Result<Picture, String>> = match pictures {
            Pictures::Made | Pictures::Folder(_) => {
                let files: Vec<(&str, Result<Vec<u8>, String>)> = detail_paths
                    .iter()
                    .map(|p| (*p, reader.for_picture(p)))
                    .collect();
                let made = images::par_map(files, &|(p, bytes)| {
                    (p, bytes.and_then(|b| detail_picture(&b, p)))
                });
                made.into_iter()
                    .map(|(p, d)| {
                        if let (Some(r), Ok(d)) = (recording.as_deref_mut(), &d) {
                            r.pictures.insert(packed::detail_key(p), vec![d.clone()]);
                        }
                        let picture = d.map(|d| match pictures {
                            Pictures::Folder(dir) => {
                                let (dir, path) = (dir.to_path_buf(), p.to_owned());
                                Picture::asked(
                                    &picture_name(pictures, &packed::detail_key(p)),
                                    0,
                                    Arc::new(move |_| {
                                        detail_picture(&folder_file(&dir, &path)?, &path)
                                    }),
                                )
                            }
                            _ => Picture::held(d),
                        });
                        (p, picture)
                    })
                    .collect()
            }
            Pictures::Packed(file) => detail_paths
                .iter()
                .map(|p| {
                    let key = packed::detail_key(p);
                    let picture = if file.holds_pictures(&key) {
                        Ok(Picture::asked(
                            &picture_name(pictures, &key),
                            0,
                            file.source(&key),
                        ))
                    } else {
                        Err(format!("{key}: not in {}", file.name()))
                    };
                    (*p, picture)
                })
                .collect(),
        };
        let mut grounds: Vec<PackGround> = Vec::with_capacity(made.len());
        for (entry, g) in made {
            match g {
                Ok(three) => {
                    let key = packed::ground_key(entry);
                    let held = match pictures {
                        Pictures::Made => three.clone().map(Picture::held),
                        Pictures::Folder(dir) => {
                            let (dir, entry) = (dir.to_path_buf(), entry.clone());
                            let source = pictures::made_together(move || {
                                let files =
                                    GroundFiles::read(&entry, &mut |p| folder_file(&dir, p))?;
                                ground(&entry, &files, side).map(Vec::from)
                            });
                            let name = picture_name(pictures, &key);
                            [0, 1, 2].map(|i| Picture::asked(&name, i, Arc::clone(&source)))
                        }
                        Pictures::Packed(file) => {
                            let (name, source) = (picture_name(pictures, &key), file.source(&key));
                            [0, 1, 2].map(|i| Picture::asked(&name, i, Arc::clone(&source)))
                        }
                    };
                    let mut g = PackGround::with_pictures(entry, &three, held);
                    if let Some(path) = entry.detail.as_deref() {
                        match details.get(path) {
                            Some(Ok(d)) => g.detail = Some(d.clone()),
                            Some(Err(e)) => problems.push(format!(
                                "ground {:?}: {e}; drawn without its detail",
                                entry.grounds
                            )),
                            None => {}
                        }
                    }
                    grounds.push(g);
                }
                Err(e) => problems.push(format!("ground {:?}: {e}", entry.grounds)),
            }
        }
        // The materials for retail pictures: the files read here, the pictures made on every
        // thread at once (or, for a packed pack, only that it holds them).
        let made: Vec<(_, Result<TextureMaterial, String>)> = match pictures {
            Pictures::Made | Pictures::Folder(_) => {
                let files: Vec<_> = manifest
                    .materials
                    .iter()
                    .map(|entry| {
                        let files =
                            materials::MaterialFiles::read(entry, &mut |p| reader.for_picture(p));
                        (entry, files)
                    })
                    .collect();
                let made = images::par_map(files, &|(entry, f)| {
                    (entry, f.and_then(|f| materials::made(entry, &f)))
                });
                made.into_iter()
                    .map(|(entry, m)| {
                        let key = packed::material_key(entry);
                        if let (Some(r), Ok(m)) = (recording.as_deref_mut(), &m) {
                            r.pictures.insert(key.clone(), m.to_vec());
                        }
                        let held = m.map(|three| match pictures {
                            Pictures::Folder(dir) => {
                                let (dir, entry) = (dir.to_path_buf(), entry.clone());
                                let source = pictures::made_together(move || {
                                    let files = materials::MaterialFiles::read(&entry, &mut |p| {
                                        folder_file(&dir, p)
                                    })?;
                                    materials::made(&entry, &files).map(Vec::from)
                                });
                                let name = picture_name(pictures, &key);
                                [0, 1, 2].map(|i| Picture::asked(&name, i, Arc::clone(&source)))
                            }
                            _ => three.map(Picture::held),
                        });
                        (entry, held.map(|p| materials::with_pictures(entry, p)))
                    })
                    .collect()
            }
            Pictures::Packed(file) => manifest
                .materials
                .iter()
                .map(|entry| {
                    let key = packed::material_key(entry);
                    let material = if file.holds_pictures(&key) {
                        let (name, source) = (picture_name(pictures, &key), file.source(&key));
                        Ok(materials::with_pictures(
                            entry,
                            [0, 1, 2].map(|i| Picture::asked(&name, i, Arc::clone(&source))),
                        ))
                    } else {
                        Err(format!("{key}: not in {}", file.name()))
                    };
                    (entry, material)
                })
                .collect(),
        };
        let mut retextured: Vec<TextureMaterial> = Vec::with_capacity(made.len());
        for (entry, m) in made {
            match m {
                Ok(m) => retextured.push(m),
                Err(e) => problems.push(format!(
                    "material {}: {e}",
                    entry
                        .textures
                        .iter()
                        .map(|t| format!("{:#010X}", t.0))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            }
        }
        // A packed pack is named by the hash of the folder it was packed from.
        let hash = match pictures {
            Pictures::Packed(file) => file.hash().to_owned(),
            Pictures::Made | Pictures::Folder(_) => reader.hash.finish(),
        };
        if let Some(r) = recording {
            r.files = reader.kept.take().unwrap_or_default();
        }
        // A cover whose model would not read grows nothing.
        let covers = manifest
            .covers
            .into_iter()
            .filter(|c| models.iter().any(|m| m.id == c.id))
            .collect();
        Ok(Self {
            name: manifest.name,
            serial: next_serial(),
            hash,
            models,
            skins,
            keep: manifest.keep.into_iter().collect(),
            keep_launchers: manifest.keep_launchers,
            images,
            image_sources,
            grounds,
            materials: retextured,
            covers,
            problems,
            lighting: manifest.lighting,
            lands: manifest.about.lands(),
        })
    }

    /// Whether the pack is made for `land`, and so drawn on a world laid there.
    #[must_use]
    pub fn is_made_for(&self, land: Land) -> bool {
        self.lands.contains(&land)
    }

    /// Whether the pack has a model for `id`.
    #[must_use]
    pub fn has(&self, id: DataId) -> bool {
        self.models.iter().any(|m| m.id == id)
    }

    /// The index of the pack's material for the retail picture `texture`, if it has one.
    #[must_use]
    pub fn material_of(&self, texture: DataId) -> Option<usize> {
        self.materials
            .iter()
            .position(|m| m.textures.contains(&texture))
    }

    /// The pack's material for `ground`, if it has one.
    #[must_use]
    pub fn ground(&self, ground: Ground) -> Option<&PackGround> {
        self.grounds
            .iter()
            .find(|g| !g.steep && g.grounds.contains(&ground))
    }

    /// The material laid on `ground`'s steep slopes, if the pack has one.
    #[must_use]
    pub fn steep_ground(&self, ground: Ground) -> Option<&PackGround> {
        self.grounds
            .iter()
            .find(|g| g.steep && g.grounds.contains(&ground))
    }

    /// How many triangles every level of every model holds.
    #[must_use]
    pub fn triangles(&self) -> usize {
        self.models
            .iter()
            .flat_map(|m| &m.lods)
            .flat_map(|l| &l.primitives)
            .map(|p| p.indices.len() / 3)
            .sum()
    }
}

/// A ground's or a material's three pictures as made or read, or why they would not be.
type Made3 = Result<[Image; 3], String>;

/// What opening the packs gave, and how long it took, in seconds.
type Opened = (Result<ArtPack, OpenError>, f64);

/// The art packs an application named, opened as one the first time they are wanted, on a thread
/// of their own ([`Self::want`]), and handed over once ([`Self::take`]): a pack that is not drawn
/// is never opened. They are wanted for a land, and only those made for it are opened; wanted for
/// another land, which other packs are made for, those are opened in their place.
#[derive(Debug, Default)]
pub struct PackOpening {
    /// The packs named, bottom first, each with the lands its manifest says it is made for; `None`
    /// for one that does not read as a pack, which is opened for every land, to say why.
    packs: Vec<(PathBuf, Option<Vec<Land>>)>,
    /// The land the packs were last wanted for, and the packs opened for it.
    wanted: Option<(Land, Vec<PathBuf>)>,
    state: Opening,
}

/// How far the packs are opened.
#[derive(Debug, Default)]
enum Opening {
    #[default]
    Unasked,
    Started(std::sync::mpsc::Receiver<Opened>),
    Taken,
}

impl PackOpening {
    /// The packs at `paths`, bottom first ([`ArtPack::open_stack`]), not yet opened; each one's
    /// manifest, and a packed file's contents, read to say whether it is a pack and which lands
    /// it is made for.
    #[must_use]
    pub fn new(paths: &[PathBuf]) -> Self {
        let packs = paths
            .iter()
            .map(|p| {
                let lands = ArtPack::manifest_at(p).ok().map(|m| m.about.lands());
                (p.clone(), lands)
            })
            .collect();
        Self {
            packs,
            wanted: None,
            state: Opening::Unasked,
        }
    }

    /// Whether a pack was named that reads as one, and will be drawn when it is wanted on a land
    /// it is made for.
    #[must_use]
    pub fn named(&self) -> bool {
        self.packs.iter().any(|(_, lands)| lands.is_some())
    }

    /// Whether a pack was named that reads as one and is made for `land`.
    #[must_use]
    pub fn named_for(&self, land: Land) -> bool {
        self.packs
            .iter()
            .any(|(_, lands)| lands.as_ref().is_some_and(|l| l.contains(&land)))
    }

    /// The packs opened for `land`, bottom first: those made for it, and any that does not read
    /// as a pack, to say why.
    fn paths_for(&self, land: Land) -> Vec<PathBuf> {
        self.packs
            .iter()
            .filter(|(_, lands)| lands.as_ref().is_none_or(|l| l.contains(&land)))
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// Whether the packs are being opened.
    #[must_use]
    pub fn opening(&self) -> bool {
        matches!(self.state, Opening::Started(_))
    }

    /// Open the packs made for `land` on a thread of their own, the first time they are wanted
    /// for it; after that, nothing, until they are wanted for a land other packs are made for,
    /// whose packs are then opened in place of any still being opened. Where none is made for
    /// `land`, nothing is opened. Where no thread can be started, they are opened here.
    pub fn want(&mut self, land: Land) {
        if self.packs.is_empty() || self.wanted.as_ref().is_some_and(|(l, _)| *l == land) {
            return;
        }
        let paths = self.paths_for(land);
        let same = self.wanted.as_ref().is_some_and(|(_, p)| *p == paths);
        self.wanted = Some((land, paths.clone()));
        if same {
            return;
        }
        if paths.is_empty() {
            self.state = Opening::Taken;
            return;
        }
        let (send, opened) = std::sync::mpsc::channel::<Opened>();
        let open = move || {
            let started = web_time::Instant::now();
            let pack = ArtPack::open_stack(&paths);
            let _ = send.send((pack, started.elapsed().as_secs_f64()));
        };
        let open = std::sync::Arc::new(std::sync::Mutex::new(Some(open)));
        let on_thread = std::sync::Arc::clone(&open);
        let spawned = crate::workers::spawn("art pack", move || {
            if let Some(open) = on_thread.lock().ok().and_then(|mut o| o.take()) {
                open();
            }
        });
        if spawned.is_err() {
            if let Some(open) = open.lock().ok().and_then(|mut o| o.take()) {
                open();
            }
        }
        self.state = Opening::Started(opened);
    }

    /// The packs opened as one, waited for: for a test. The wait guards only against a hang.
    #[cfg(test)]
    fn wait(&mut self) -> Option<Opened> {
        let Opening::Started(opened) = &self.state else {
            return None;
        };
        let got = opened
            .recv_timeout(std::time::Duration::from_secs(300))
            .ok();
        self.state = Opening::Taken;
        got
    }

    /// The packs opened as one, and how long that took in seconds, once they are: handed over
    /// once, or why they would not open.
    pub fn take(&mut self) -> Option<Opened> {
        let Opening::Started(opened) = &self.state else {
            return None;
        };
        let got = match opened.try_recv() {
            Ok(got) => got,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                (Err("the art pack's thread ended".to_owned()), 0.0)
            }
        };
        self.state = Opening::Taken;
        Some(got)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental hi-fi art packs)
    use super::*;

    #[test]
    fn the_art_pack_answers_first_then_the_classic_look_then_the_world() {
        let tree = DataId(0x0200_0258);
        let rock = DataId(0x0200_05C9);
        let house = DataId(0x0200_0001);
        let pack_has = |id: DataId| id == tree;
        let classic_takes = |id: DataId, building: bool| id == rock || (id == house && building);
        let both = Looks {
            pack: Some(&pack_has),
            classic: Some(&classic_takes),
        };
        assert_eq!(both.of(tree, false), Look::ArtPack);
        assert_eq!(both.of(rock, false), Look::Classic);
        assert_eq!(both.of(house, true), Look::Classic);
        assert_eq!(both.of(house, false), Look::Retail);
        // The pack off (the retail look asked for, or no presentation that draws it): the
        // classic look and the world answer as they do without a pack.
        let no_pack = Looks {
            pack: None,
            classic: Some(&classic_takes),
        };
        assert_eq!(no_pack.of(tree, false), Look::Retail);
        assert_eq!(no_pack.of(rock, false), Look::Classic);
        // No classic look chosen.
        let pack_only = Looks {
            pack: Some(&pack_has),
            classic: None,
        };
        assert_eq!(pack_only.of(tree, false), Look::ArtPack);
        assert_eq!(pack_only.of(rock, false), Look::Retail);
        let neither = Looks {
            pack: None,
            classic: None,
        };
        assert_eq!(neither.of(tree, false), Look::Retail);
    }

    /// A pack of one model with two levels, a triangle each, its picture shared.
    fn files() -> HashMap<String, Vec<u8>> {
        let mut bin = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 3.0, 0.0]] {
            for c in p {
                bin.extend(c.to_le_bytes());
            }
        }
        let gltf = r#"{"asset": {"version": "2.0"}, "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "material": 0}]}],
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}], "images": [{"uri": "bark.png"}],
            "buffers": [{"uri": "tri.bin", "byteLength": 36}],
            "bufferViews": [{"buffer": 0, "byteLength": 36}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}]}"#;
        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, 1, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().expect("header");
            w.write_image_data(&[200, 100, 50, 255]).expect("data");
        }
        let mut f = HashMap::new();
        f.insert("tree/lod0.gltf".to_owned(), gltf.as_bytes().to_vec());
        f.insert("tree/lod1.gltf".to_owned(), gltf.as_bytes().to_vec());
        f.insert("tree/tri.bin".to_owned(), bin);
        f.insert("tree/bark.png".to_owned(), png_bytes);
        f
    }

    const MANIFEST: &str = r#"
[pack]
name = "Test"
format = 1
[[model]]
id = "0x02000258"
foliage = true
author = "a"
tool = "t"
license = "CC0-1.0"
[[model.lod]]
file = "tree/lod0.gltf"
distance = 30
[[model.lod]]
file = "tree/lod1.gltf"
[[model]]
id = "0x020005C9"
author = "a"
tool = "t"
license = "CC0-1.0"
[[model.lod]]
file = "rock/missing.gltf"
"#;

    #[test]
    fn a_pack_reads_its_models_through_one_function_of_a_path_and_leaves_out_what_will_not_read() {
        let files = files();
        let mut asked: Vec<String> = Vec::new();
        let pack = ArtPack::open(MANIFEST, &mut |path| {
            asked.push(path.to_owned());
            files
                .get(path)
                .cloned()
                .ok_or_else(|| format!("{path}: missing"))
        })
        .expect("the pack opens");
        assert_eq!(pack.name, "Test");
        assert!(pack.has(DataId(0x0200_0258)));
        assert!(!pack.has(DataId(0x0200_05C9)), "its model would not read");
        assert_eq!(pack.problems.len(), 1);
        assert!(
            pack.problems[0].contains("0x020005C9"),
            "{:?}",
            pack.problems
        );
        let tree = &pack.models[0];
        assert!(tree.foliage);
        assert_eq!(
            tree.lods.iter().map(|l| l.distance).collect::<Vec<_>>(),
            [30.0, f32::INFINITY]
        );
        // Both levels name the same picture: it is read once.
        assert_eq!(pack.images.len(), 1);
        assert_eq!(asked.iter().filter(|p| *p == "tree/bark.png").count(), 1);
        assert_eq!(
            tree.lods[1].primitives[0].material.base_color_image,
            Some(0)
        );
        assert!(pack.images[0].im().srgb);
        // One texel: stretched to a whole block and compressed.
        assert_eq!(pack.images[0].im().format, Some(images::BlockFormat::Bc7));
        assert_eq!(
            (pack.images[0].im().width, pack.images[0].im().height),
            (4, 4)
        );
        assert_eq!(pack.triangles(), 2);
        // The triangle stands three metres high, upright.
        let (centre, radius) = tree.bounds;
        assert!((centre[2] - 1.5).abs() < 1e-6, "{centre:?}");
        assert!(radius > 1.5 && radius < 1.6, "{radius}");
        // A manifest whose every model fails opens nothing.
        let none = ArtPack::open(
            &MANIFEST.replace("tree/lod0.gltf", "nowhere.gltf"),
            &mut |p| {
                if p.starts_with("tree/") {
                    files.get(p).cloned().ok_or_else(|| p.to_owned())
                } else {
                    Err(format!("{p}: missing"))
                }
            },
        );
        assert!(none.is_err());
        // A model whose picture will not decode is left out with a line naming the picture.
        let mut broken = files.clone();
        broken.insert("tree/bark.png".to_owned(), b"not a png".to_vec());
        let e = ArtPack::open(MANIFEST, &mut |p| {
            broken
                .get(p)
                .cloned()
                .ok_or_else(|| format!("{p}: missing"))
        })
        .expect_err("no model reads");
        assert!(e.contains("0x02000258: tree/bark.png"), "{e}");
    }

    fn png_of(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().expect("header");
            w.write_image_data(rgba).expect("data");
        }
        bytes
    }

    #[test]
    fn a_material_with_only_a_base_color_keeps_its_flat_bend_and_surface_one_block_across() {
        let mut files = HashMap::new();
        files.insert(
            "m/wall.png".to_owned(),
            png_of(16, 16, &[90, 60, 30, 255].repeat(256)),
        );
        let manifest = r#"
[pack]
name = "Pictures"
format = 1
[[material]]
texture = "0x0500287C"
base_color = "m/wall.png"
author = "a"
tool = "t"
license = "CC0-1.0"
"#;
        let pack = ArtPack::open(manifest, &mut |path| {
            files
                .get(path)
                .cloned()
                .ok_or_else(|| format!("{path}: missing"))
        })
        .expect("the pack opens");
        assert_eq!(pack.materials.len(), 1, "{:?}", pack.problems);
        let wall = &pack.materials[0];
        assert_eq!((wall.albedo.im().width, wall.albedo.im().height), (16, 16));
        assert_eq!((wall.normal.im().width, wall.normal.im().height), (4, 4));
        assert_eq!((wall.surface.im().width, wall.surface.im().height), (4, 4));
    }

    #[test]
    fn a_material_for_a_retail_picture_keeps_its_alpha_and_is_read_as_the_retail_picture_is() {
        let mut files = HashMap::new();
        // An eight by eight picture whose left half is cut away (alpha 0), as a retail cut-out
        // picture is; a normal picture leaning toward the picture's right.
        let mut base = Vec::new();
        for _ in 0..8 {
            for x in 0..8 {
                base.extend([120, 90, 60, if x < 4 { 0 } else { 255 }]);
            }
        }
        files.insert("m/wall.png".to_owned(), png_of(8, 8, &base));
        files.insert(
            "m/wall_n.png".to_owned(),
            png_of(8, 8, &[160, 128, 230, 255].repeat(64)),
        );
        files.insert(
            "m/wall_r.png".to_owned(),
            png_of(8, 8, &[50, 0, 0, 255].repeat(64)),
        );
        // A picture whose sides are not whole blocks is stretched to them.
        files.insert(
            "m/floor.png".to_owned(),
            png_of(6, 5, &[10, 200, 30, 255].repeat(30)),
        );
        let manifest = r#"
[pack]
name = "Materials"
format = 1
[[material]]
texture = ["0x0500287C", "0x0500287D"]
base_color = "m/wall.png"
normal = "m/wall_n.png"
roughness = "m/wall_r.png"
normal_scale = 2.0
author = "a"
tool = "t"
license = "CC0-1.0"
[[material]]
texture = "0x05002752"
base_color = "m/floor.png"
author = "a"
tool = "t"
license = "CC0-1.0"
[[material]]
texture = "0x05001CB4"
base_color = "m/missing.png"
author = "a"
tool = "t"
license = "CC0-1.0"
"#;
        let pack = ArtPack::open(manifest, &mut |path| {
            files
                .get(path)
                .cloned()
                .ok_or_else(|| format!("{path}: missing"))
        })
        .expect("the pack opens");
        assert_eq!(pack.materials.len(), 2, "{:?}", pack.problems);
        assert!(
            pack.problems[0].contains("0x05001CB4"),
            "{:?}",
            pack.problems
        );
        assert_eq!(pack.material_of(DataId(0x0500_287D)), Some(0));
        assert_eq!(pack.material_of(DataId(0x0500_2752)), Some(1));
        assert_eq!(pack.material_of(DataId(0x0500_1CB4)), None);
        let wall = &pack.materials[0];
        // Read as stored, as the retail picture is, and compressed in blocks.
        assert!(!wall.albedo.im().srgb);
        assert_eq!(wall.albedo.im().format, Some(images::BlockFormat::Bc7));
        let texels = dereth_render::block_codec::decode(
            images::BlockFormat::Bc7,
            8,
            8,
            &wall.albedo.im().levels[0],
        );
        // The cut-away half keeps its alpha, the rest its color.
        for y in 0..8 {
            for x in 0..8 {
                let t = &texels[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4];
                if x < 4 {
                    assert!(t[3] < 8, "{x},{y}: {t:?}");
                } else {
                    assert!(t[3] > 247, "{x},{y}: {t:?}");
                    assert!(t[0].abs_diff(120) <= 4 && t[2].abs_diff(60) <= 4, "{t:?}");
                }
            }
        }
        // The normal leans twice as far as its picture: 160 is 0.25 of the way; bent, 0.5.
        let normal = dereth_render::block_codec::decode(
            images::BlockFormat::Bc5,
            8,
            8,
            &wall.normal.im().levels[0],
        );
        let x = f32::from(normal[0]) / 255.0 * 2.0 - 1.0;
        assert!((x - 0.5).abs() < 0.04, "{x}");
        // The roughness and occlusion at half the size; occlusion none where it names none.
        assert_eq!((wall.surface.im().width, wall.surface.im().height), (4, 4));
        let surface = dereth_render::block_codec::decode(
            images::BlockFormat::Bc5,
            4,
            4,
            &wall.surface.im().levels[0],
        );
        assert!(
            surface[0].abs_diff(50) <= 3 && surface[1] > 250,
            "{:?}",
            &surface[..4]
        );
        let floor = &pack.materials[1];
        assert_eq!((floor.albedo.im().width, floor.albedo.im().height), (8, 8));
    }

    #[test]
    fn a_ground_material_packs_its_pictures_three_to_a_material_at_one_size() {
        let mut files = HashMap::new();
        files.insert(
            "g/a.png".to_owned(),
            png_of(2, 2, &[200, 100, 50, 255].repeat(4)),
        );
        files.insert(
            "g/a_h.png".to_owned(),
            png_of(2, 2, &[90, 0, 0, 255].repeat(4)),
        );
        files.insert(
            "g/a_n.png".to_owned(),
            png_of(2, 2, &[140, 120, 255, 255].repeat(4)),
        );
        // The second material's pictures are larger: they are brought to the first's size.
        files.insert(
            "g/b.png".to_owned(),
            png_of(4, 4, &[10, 20, 30, 255].repeat(16)),
        );
        files.insert(
            "g/b_r.png".to_owned(),
            png_of(4, 4, &[60, 0, 0, 255].repeat(16)),
        );
        let manifest = r#"
[pack]
name = "Ground"
format = 1
[[terrain]]
ground = [1, 9]
base_color = "g/a.png"
height = "g/a_h.png"
normal = "g/a_n.png"
size = 4
author = "a"
tool = "t"
license = "CC0-1.0"
[[terrain]]
ground = "road"
base_color = "g/b.png"
roughness = "g/b_r.png"
size = 8
author = "a"
tool = "t"
license = "CC0-1.0"
[[terrain]]
ground = 3
base_color = "g/missing.png"
size = 8
author = "a"
tool = "t"
license = "CC0-1.0"
"#;
        let pack = ArtPack::open(manifest, &mut |p| {
            files.get(p).cloned().ok_or_else(|| format!("{p}: missing"))
        })
        .expect("a pack of grounds alone opens");
        assert!(pack.models.is_empty());
        assert_eq!(pack.grounds.len(), 2, "{:?}", pack.problems);
        assert!(
            pack.problems[0].contains("missing.png"),
            "{:?}",
            pack.problems
        );
        // Two texels a side are not whole blocks: the pictures stay four bytes a texel.
        let grass = pack.ground(Ground::Type(9)).expect("type 9");
        assert_eq!(&grass.albedo.im().levels[0][..4], &[200, 100, 50, 90]);
        assert_eq!(&grass.normal.im().levels[0][..4], &[140, 120, 0, 255]);
        // The roughness and occlusion at half the size: one texel.
        assert_eq!(
            (grass.surface.im().width, grass.surface.im().height),
            (1, 1)
        );
        assert_eq!(&grass.surface.im().levels[0][..4], &[230, 255, 0, 255]);
        assert!(grass.albedo.im().srgb && !grass.normal.im().srgb && !grass.surface.im().srgb);
        assert_eq!(grass.albedo.im().format, None);
        let road = pack.ground(Ground::Road).expect("the road");
        assert_eq!((road.albedo.im().width, road.albedo.im().height), (2, 2));
        assert_eq!(&road.albedo.im().levels[0][..4], &[10, 20, 30, 128]);
        assert_eq!(&road.normal.im().levels[0][..4], &[128, 128, 0, 255]);
        assert_eq!(&road.surface.im().levels[0][..4], &[60, 255, 0, 255]);
        assert!(pack.ground(Ground::Type(3)).is_none());
    }

    #[test]
    fn a_ground_materials_pictures_are_compressed_in_blocks_and_read_back_closely() {
        use images::BlockFormat;
        // Eight texels a side: whole blocks.
        let mut files = HashMap::new();
        let ramp = |c: [u8; 3]| -> Vec<u8> {
            (0..64u8)
                .flat_map(|k| {
                    [
                        c[0].saturating_add(k),
                        c[1],
                        c[2].saturating_add(k / 2),
                        255,
                    ]
                })
                .collect()
        };
        files.insert("g/a.png".to_owned(), png_of(8, 8, &ramp([100, 140, 20])));
        files.insert("g/a_h.png".to_owned(), png_of(8, 8, &ramp([60, 0, 0])));
        files.insert("g/a_n.png".to_owned(), png_of(8, 8, &ramp([110, 150, 255])));
        files.insert("g/a_r.png".to_owned(), png_of(8, 8, &ramp([180, 0, 0])));
        let manifest = r#"
[pack]
name = "Ground"
format = 1
[[terrain]]
ground = 1
base_color = "g/a.png"
height = "g/a_h.png"
normal = "g/a_n.png"
roughness = "g/a_r.png"
size = 4
author = "a"
tool = "t"
license = "CC0-1.0"
"#;
        let pack = ArtPack::open(manifest, &mut |p| {
            files.get(p).cloned().ok_or_else(|| format!("{p}: missing"))
        })
        .expect("the pack opens");
        let g = pack.ground(Ground::Type(1)).expect("type 1");
        assert_eq!(g.albedo.im().format, Some(BlockFormat::Bc7));
        assert_eq!(g.normal.im().format, Some(BlockFormat::Bc5));
        assert_eq!(g.surface.im().format, Some(BlockFormat::Bc5));
        assert_eq!((g.surface.im().width, g.albedo.im().width), (4, 8));
        // A quarter of four bytes a texel: two by two blocks of sixteen bytes; the half-size
        // surface one block; every level down to one texel, a block each.
        assert_eq!(g.albedo.im().levels[0].len(), 4 * 16);
        assert_eq!(g.albedo.im().levels.len(), 4);
        assert_eq!(g.surface.im().levels[0].len(), 16);
        let decode = |i: &Image| {
            dereth_render::block_codec::decode(
                i.format.expect("blocks"),
                i.width,
                i.height,
                &i.levels[0],
            )
        };
        let close = |a: &[u8], b: &[u8], channels: &[usize]| {
            a.chunks(4)
                .zip(b.chunks(4))
                .all(|(p, q)| channels.iter().all(|c| p[*c].abs_diff(q[*c]) <= 6))
        };
        let base = ramp([100, 140, 20]);
        let height = ramp([60, 0, 0]);
        let want: Vec<u8> = base
            .chunks(4)
            .zip(height.chunks(4))
            .flat_map(|(c, h)| [c[0], c[1], c[2], h[0]])
            .collect();
        assert!(close(&decode(&g.albedo.im()), &want, &[0, 1, 2, 3]));
        let normal = ramp([110, 150, 255]);
        assert!(close(&decode(&g.normal.im()), &normal, &[0, 1]));
        // The roughness in red, nothing of the occlusion named: whole in green.
        let surface = decode(&g.surface.im());
        assert!(surface.chunks(4).all(|t| t[1] >= 254));
    }

    #[test]
    fn the_retail_ground_holds_retails_masks_and_its_pictures_where_the_pack_has_no_material() {
        use dereth_assets::region::{CodeTexture, TerrainDesc, TexMerge};
        let desc = |t: u32, gid: u32| TerrainDesc {
            terrain_type: t,
            tex_gid: DataId(gid),
            tex_tiling: 2,
            max_vert_bright: 0,
            min_vert_bright: 0,
            max_vert_saturate: 0,
            min_vert_saturate: 0,
            max_vert_hue: 0,
            min_vert_hue: 0,
            detail_tex_tiling: 0,
            detail_tex_gid: DataId(0),
        };
        let code = |c: u32, gid: u32| CodeTexture {
            code: c,
            tex_gid: DataId(gid),
        };
        let tm = TexMerge {
            base_tex_size: 16,
            corner_terrain_maps: vec![code(8, 0x0500_0100), code(8, 0x0500_0101)],
            side_terrain_maps: vec![code(9, 0x0500_0200)],
            // The road's first mask is a corner mask too: it is held once.
            road_maps: vec![code(8, 0x0500_0100), code(10, 0x0500_0300)],
            roads_across_cells: false,
            terrain_desc: vec![
                desc(0, 0x0600_0000),
                desc(1, 0x0600_0001),
                desc(16, 0x0600_0016),
                desc(22, 0x0600_0016),
                desc(32, 0x0600_0020),
            ],
        };
        let mut pack = ArtPack {
            name: String::new(),
            serial: 0,
            hash: String::new(),
            models: Vec::new(),
            skins: Vec::new(),
            keep: std::collections::BTreeSet::new(),
            keep_launchers: false,
            images: Vec::new(),
            image_sources: Vec::new(),
            grounds: Vec::new(),
            materials: Vec::new(),
            covers: Vec::new(),
            problems: Vec::new(),
            lighting: None,
            lands: vec![Land::Game],
        };
        let one = images::with_levels(4, 4, vec![9; 64], true, None);
        pack.grounds.push(PackGround {
            grounds: vec![Ground::Type(1), Ground::Road],
            albedo: Picture::held(one.clone()),
            normal: Picture::held(one.clone()),
            surface: Picture::held(one),
            side: 4,
            color: [0.0; 4],
            size: 4.0,
            normal_scale: 1.0,
            detail: None,
            detail_size: 1.0,
            detail_strength: 1.0,
            pebbles: true,
            steep: false,
            credit: Credit::default(),
        });
        let mut asked = Vec::new();
        let ground = RetailGround::of(&tm, &pack, &mut |id| {
            asked.push(id.0);
            Some((2, 2, vec![id.0.to_le_bytes()[0]; 16]))
        });
        assert_eq!(
            ground.masks.iter().map(|(id, _)| id.0).collect::<Vec<_>>(),
            [0x0500_0100, 0x0500_0101, 0x0500_0200, 0x0500_0300]
        );
        assert_eq!(ground.mask(DataId(0x0500_0300)), Some(3));
        assert_eq!(ground.mask(DataId(0x0500_0999)), None);
        // Type 1 and the road have the pack's materials. Every other type is drawn with the
        // first description's picture unless it has one of its own; the water's is shared.
        let by_picture: Vec<Vec<u8>> = ground.pictures.iter().map(|p| p.grounds.clone()).collect();
        assert_eq!(by_picture[1], [16, 22]);
        assert!(by_picture[0].contains(&0) && by_picture[0].contains(&31));
        assert!(!by_picture.iter().flatten().any(|g| *g == 1 || *g == 32));
        // Brought to the pack's size and compressed, a level height, a flat normal, a wet sheen on
        // the water (its roughness and occlusion at half the size, two texels: not compressed).
        let water = &ground.pictures[1];
        assert_eq!((water.albedo.width, water.tiling), (4, 2));
        assert_eq!(water.albedo.format, Some(images::BlockFormat::Bc7));
        let albedo = dereth_render::block_codec::decode(
            images::BlockFormat::Bc7,
            4,
            4,
            &water.albedo.levels[0],
        );
        assert!(albedo.chunks(4).all(|t| t[3].abs_diff(128) <= 1));
        let normal = dereth_render::block_codec::decode(
            images::BlockFormat::Bc5,
            4,
            4,
            &water.normal.levels[0],
        );
        assert!(normal.chunks(4).all(|t| t[0] == 128 && t[1] == 128));
        assert_eq!(water.surface.width, 2);
        assert_eq!(&water.surface.levels[0][..2], &[100, 255]);
        assert_eq!(ground.pictures[0].surface.levels[0][0], 220);
        // A mask's alpha is kept in its red (two texels a side: not compressed).
        assert_eq!(&ground.masks[1].1.levels[0][..4], &[0x01, 0, 0, 255]);
        // Each picture read once.
        assert_eq!(asked.iter().filter(|a| **a == 0x0600_0016).count(), 1);
        // A broad picture for every ground, the pack's too, at its repeats; a 2 by 2 picture has
        // no level 64 texels wide, so it is plain grey.
        assert_eq!(ground.broad.len(), 33);
        assert!(ground
            .broad
            .iter()
            .all(|(i, k)| i.width == BROAD_SIZE && *k == 2));
        assert_eq!(&ground.broad[1].0.levels[0][..4], &[128, 128, 128, 255]);
    }

    /// A folder of its own for one test, empty.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dereth-art-pack-stack-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        dir
    }

    /// The pack `manifest` in `dir`, with `files` beside it.
    fn write_pack(dir: &Path, manifest: &str, files: &[(String, Vec<u8>)]) {
        std::fs::write(dir.join(MANIFEST_FILE), manifest).expect("the manifest");
        for (path, bytes) in files {
            let at = dir.join(path);
            std::fs::create_dir_all(at.parent().expect("a parent")).expect("its folder");
            std::fs::write(at, bytes).expect("the file");
        }
    }

    /// The tree's files of [`files`], under `model/` in place of `tree/`.
    fn model_files(model: &str) -> Vec<(String, Vec<u8>)> {
        files()
            .into_iter()
            .map(|(path, bytes)| (path.replacen("tree/", &format!("{model}/"), 1), bytes))
            .collect()
    }

    const CREDIT: &str = "author = \"a\"\ntool = \"t\"\nlicense = \"CC0-1.0\"\n";
    #[test]
    fn a_named_pack_is_read_only_for_its_manifest_until_it_is_wanted_then_opened_once() {
        let dir = folder("wanted");
        write_pack(&dir, MANIFEST, &files().into_iter().collect::<Vec<_>>());
        let mut opening = PackOpening::new(std::slice::from_ref(&dir));
        assert!(opening.named(), "its manifest reads");
        // Not wanted (the remaster off): nothing opened, however often it is looked at.
        for _ in 0..3 {
            assert!(opening.take().is_none());
        }
        assert!(!opening.opening());
        opening.want(Land::Game);
        assert!(opening.opening());
        let (pack, seconds) = opening.wait().expect("it opens");
        let pack = pack.expect("the pack");
        assert_eq!(pack.name, "Test");
        assert!(seconds >= 0.0);
        // Wanted again: not opened again.
        opening.want(Land::Game);
        assert!(!opening.opening() && opening.take().is_none());
        let _ = std::fs::remove_dir_all(&dir);
        // Where no pack is, none is named, and wanting it opens nothing.
        let mut none = PackOpening::new(&[dir.join("nowhere")]);
        assert!(!none.named());
        assert!(!PackOpening::new(&[]).named());
        none.want(Land::Game);
        assert!(matches!(none.wait(), Some((Err(_), _))));
    }

    /// A stack is opened from the packs made for the land it is wanted for: on the game's own land
    /// the one that names none, on New Dereth's the one that names it. A pack made for the game's
    /// land alone is not opened on New Dereth's; wanted for another land the same packs are made
    /// for, nothing is opened again; and a stack is made for the lands every pack of it is.
    #[test]
    fn a_stack_opens_only_the_packs_made_for_the_land_it_is_wanted_for() {
        let pack_in = |name: &str, made_for: &str| {
            let dir = folder(name);
            let manifest =
                MANIFEST.replace("name = \"Test\"", &format!("name = \"{name}\"\n{made_for}"));
            write_pack(&dir, &manifest, &files().into_iter().collect::<Vec<_>>());
            dir
        };
        let game = pack_in("game", "");
        let new_dereth = pack_in("newdereth", "made_for = \"newdereth\"");
        let both = pack_in("both", "made_for = [\"end-of-retail\", \"newdereth\"]");
        let opened = |opening: &mut PackOpening| {
            assert!(opening.opening(), "being opened");
            opening.wait().expect("it opens").0.expect("the pack")
        };

        let mut stack = PackOpening::new(&[game.clone(), new_dereth.clone()]);
        assert!(stack.named_for(Land::Game) && stack.named_for(Land::NewDereth));
        stack.want(Land::Game);
        let pack = opened(&mut stack);
        assert_eq!(pack.name, "game", "the pack that names none");
        assert!(pack.is_made_for(Land::Game) && !pack.is_made_for(Land::NewDereth));
        stack.want(Land::Game);
        assert!(!stack.opening(), "not again for the same land");
        stack.want(Land::NewDereth);
        let pack = opened(&mut stack);
        assert_eq!(pack.name, "newdereth");
        assert_eq!(pack.lands, [Land::NewDereth]);

        let mut alone = PackOpening::new(std::slice::from_ref(&game));
        assert!(alone.named() && !alone.named_for(Land::NewDereth));
        alone.want(Land::NewDereth);
        assert!(
            !alone.opening() && alone.take().is_none(),
            "nothing for New Dereth"
        );
        alone.want(Land::Game);
        assert!(opened(&mut alone).is_made_for(Land::Game));

        let mut shared = PackOpening::new(&[game.clone(), both.clone()]);
        shared.want(Land::Game);
        let pack = opened(&mut shared);
        assert_eq!(pack.name, "game + both");
        assert_eq!(
            pack.lands,
            [Land::Game],
            "the lands every pack of it is made for"
        );
        let mut one = PackOpening::new(std::slice::from_ref(&both));
        one.want(Land::Game);
        assert_eq!(opened(&mut one).lands, [Land::Game, Land::NewDereth]);
        one.want(Land::NewDereth);
        assert!(!one.opening(), "the same pack: not opened again");
        for dir in [game, new_dereth, both] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_folder_packs_pictures_are_made_again_from_its_files_each_time_they_are_asked_for() {
        let dir = folder("pictures");
        let files = files();
        write_pack(
            &dir,
            MANIFEST,
            &files.clone().into_iter().collect::<Vec<_>>(),
        );
        let pack = ArtPack::open_dir(&dir).expect("the folder opens");
        let held = ArtPack::open(MANIFEST, &mut |p| {
            files.get(p).cloned().ok_or_else(|| format!("{p}: missing"))
        })
        .expect("opens");
        assert!(held.images.iter().all(Picture::is_held));
        assert!(pack.images.iter().all(|p| !p.is_held()), "none held");
        assert_eq!(pack.images, held.images, "made as the files make them");
        // The file changed: the picture asked for again is made from it as it is now.
        let mut green = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut green, 1, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().expect("header");
            w.write_image_data(&[20, 200, 50, 255]).expect("data");
        }
        std::fs::write(dir.join("tree/bark.png"), green).expect("the file");
        let again = pack.images[0].image().expect("made again");
        let _ = std::fs::remove_dir_all(&dir);
        assert_ne!(again, held.images[0].im());
    }

    #[test]
    fn a_later_pack_in_a_stack_takes_what_it_claims_out_of_the_packs_below_it() {
        let manifest = |text: &str| ArtPackManifest::parse(text).expect("the manifest reads");
        let bottom = format!(
            "[pack]\nname = \"Bottom\"\nformat = 1\n\
             [[model]]\nid = \"0x02000258\"\n{CREDIT}[[model.lod]]\nfile = \"tree/lod0.gltf\"\n\
             [[model]]\nid = \"0x020005C9\"\n{CREDIT}[[model.lod]]\nfile = \"rock/lod0.gltf\"\n\
             [[terrain]]\nground = [1, 9]\nbase_color = \"g/a.png\"\nsize = 4\n{CREDIT}\
             [[steep]]\nground = [9]\nbase_color = \"g/s.png\"\nsize = 4\n{CREDIT}\
             [[material]]\ntexture = [\"0x05000001\", \"0x05000002\"]\nbase_color = \"m/a.png\"\n{CREDIT}\
             [[material]]\ntexture = \"0x05000003\"\nbase_color = \"m/c.png\"\n{CREDIT}"
        );
        let top = format!(
            "[pack]\nname = \"Top\"\nformat = 1\n\
             [[model]]\nid = \"0x020005C9\"\n{CREDIT}[[model.lod]]\nfile = \"rock/lod0.gltf\"\n\
             [[terrain]]\nground = [9]\nbase_color = \"g/b.png\"\nsize = 2\n{CREDIT}\
             [[material]]\ntexture = [\"0x05000002\", \"0x05000003\"]\nbase_color = \"m/b.png\"\n{CREDIT}"
        );
        let mut stack = vec![manifest(&bottom), manifest(&top)];
        keep_winners(&mut stack);
        let [below, above] = &stack[..] else {
            panic!("two manifests")
        };
        assert_eq!(
            below.models.iter().map(|m| m.id).collect::<Vec<_>>(),
            [DataId(0x0200_0258)],
            "the rock is the top pack's"
        );
        assert_eq!(below.grounds.len(), 2);
        assert_eq!(
            below.grounds[0].grounds,
            [Ground::Type(1)],
            "flat ground 9 is the top pack's"
        );
        assert!(
            below.grounds[1].steep && below.grounds[1].grounds == [Ground::Type(9)],
            "the steep slopes of ground 9 are still the bottom pack's"
        );
        assert_eq!(
            below
                .materials
                .iter()
                .map(|m| m.textures.clone())
                .collect::<Vec<_>>(),
            [vec![DataId(0x0500_0001)]],
            "a material left with no picture is taken out"
        );
        assert_eq!(*above, manifest(&top), "the top pack keeps all it has");
    }

    #[test]
    fn a_stack_reads_only_what_it_draws_and_a_later_packs_model_and_ground_win() {
        let (bottom, top) = (folder("bottom"), folder("top"));
        // The bottom pack's rock is never read: the top pack has one, so its files need not be
        // there at all.
        let mut bottom_files = files().into_iter().collect::<Vec<_>>();
        bottom_files.push((
            "g/a.png".to_owned(),
            png_of(2, 2, &[200, 100, 50, 255].repeat(4)),
        ));
        write_pack(
            &bottom,
            &format!(
                "[pack]\nname = \"Bottom\"\nformat = 1\n\
                 [[model]]\nid = \"0x02000258\"\n{CREDIT}[[model.lod]]\nfile = \"tree/lod0.gltf\"\n\
                 [[model]]\nid = \"0x020005C9\"\n{CREDIT}[[model.lod]]\nfile = \"rock/lod0.gltf\"\n\
                 [[terrain]]\nground = [1, 9]\nbase_color = \"g/a.png\"\nsize = 4\n{CREDIT}\
                 [lighting]\nsun = 1.1\ntint = 0.8\n[lighting.rainy]\nfog_density = 1.5\nhaze = 0.2\n"
            ),
            &bottom_files,
        );
        let mut top_files = model_files("rock");
        top_files.push((
            "g/b.png".to_owned(),
            png_of(2, 2, &[10, 20, 30, 255].repeat(4)),
        ));
        write_pack(
            &top,
            &format!(
                "[pack]\nname = \"Top\"\nformat = 1\n\
                 [[model]]\nid = \"0x020005C9\"\n{CREDIT}[[model.lod]]\nfile = \"rock/lod0.gltf\"\n\
                 [[terrain]]\nground = [9]\nbase_color = \"g/b.png\"\nsize = 2\n{CREDIT}\
                 [lighting]\nsun = 1.3\n[lighting.rainy]\nfog_density = 2.0\n"
            ),
            &top_files,
        );
        let pack = ArtPack::open_stack(&[bottom.clone(), top.clone()]).expect("the stack opens");
        assert!(pack.problems.is_empty(), "{:?}", pack.problems);
        assert_eq!(pack.name, "Bottom + Top");
        assert!(pack.has(DataId(0x0200_0258)) && pack.has(DataId(0x0200_05C9)));
        assert_eq!(pack.models.len(), 2, "one model an object");
        // Each model's picture is its own pack's, numbered past the pictures below it.
        let picture_of = |id: u32| {
            let m = pack
                .models
                .iter()
                .find(|m| m.id == DataId(id))
                .expect("the model");
            let i = m.lods[0].primitives[0]
                .material
                .base_color_image
                .expect("a picture");
            pack.image_sources[i as usize].folder.clone()
        };
        assert_eq!(picture_of(0x0200_0258), Some(bottom.clone()));
        assert_eq!(picture_of(0x0200_05C9), Some(top.clone()));
        assert_eq!(pack.ground(Ground::Type(9)).map(|g| g.size), Some(2.0));
        assert_eq!(pack.ground(Ground::Type(1)).map(|g| g.size), Some(4.0));
        let lighting: toml::Table = pack
            .lighting
            .as_deref()
            .expect("lighting")
            .parse()
            .expect("it reads");
        assert_eq!(lighting["sun"].as_float(), Some(1.3), "the top pack's key");
        assert_eq!(
            lighting["tint"].as_float(),
            Some(0.8),
            "the bottom pack's own"
        );
        assert_eq!(lighting["rainy"]["fog_density"].as_float(), Some(2.0));
        assert_eq!(lighting["rainy"]["haze"].as_float(), Some(0.2));

        let alone = ArtPack::open_path(&bottom).expect("the bottom pack opens");
        assert!(
            alone.problems.iter().any(|p| p.contains("rock/lod0.gltf")),
            "alone, the bottom pack reads its rock, which is not there: {:?}",
            alone.problems
        );
        let _ = (
            std::fs::remove_dir_all(&bottom),
            std::fs::remove_dir_all(&top),
        );
    }

    /// A body of one triangle on `part_00`, carrying the picture `skin/<picture>`.
    fn skin_files(picture: &str, rgba: [u8; 4]) -> Vec<(String, Vec<u8>)> {
        let mut bin = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            bin.extend(p.iter().flat_map(|c| c.to_le_bytes()));
        }
        for uv in [[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0]] {
            bin.extend(uv.iter().flat_map(|c| c.to_le_bytes()));
        }
        bin.extend([0u8; 12]);
        for _ in 0..3 {
            bin.extend([1.0f32, 0.0, 0.0, 0.0].iter().flat_map(|c| c.to_le_bytes()));
        }
        let gltf = format!(
            r#"{{"asset": {{"version": "2.0"}}, "scenes": [{{"nodes": [0, 1]}}],
            "nodes": [{{"name": "part_00"}}, {{"mesh": 0, "skin": 0}}],
            "skins": [{{"joints": [0]}}],
            "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0, "TEXCOORD_0": 1,
                "JOINTS_0": 2, "WEIGHTS_0": 3}}, "material": 0}}]}}],
            "materials": [{{"pbrMetallicRoughness": {{"baseColorTexture": {{"index": 0}}}}}}],
            "textures": [{{"source": 0}}], "images": [{{"uri": "{picture}"}}],
            "buffers": [{{"uri": "skin.bin", "byteLength": 120}}],
            "bufferViews": [{{"buffer": 0, "byteOffset": 0, "byteLength": 36}},
                {{"buffer": 0, "byteOffset": 36, "byteLength": 24}},
                {{"buffer": 0, "byteOffset": 60, "byteLength": 12}},
                {{"buffer": 0, "byteOffset": 72, "byteLength": 48}}],
            "accessors": [{{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
                {{"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2"}},
                {{"bufferView": 2, "componentType": 5121, "count": 3, "type": "VEC4"}},
                {{"bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4"}}]}}"#
        );
        vec![
            ("skin/body.gltf".to_owned(), gltf.into_bytes()),
            ("skin/skin.bin".to_owned(), bin),
            (format!("skin/{picture}"), png_of(1, 1, &rgba)),
        ]
    }

    #[test]
    fn a_stack_keeps_its_packs_bodies_and_the_weenies_each_keeps_and_a_later_packs_body_wins() {
        let (bottom, top) = (folder("skin-bottom"), folder("skin-top"));
        let skin = |setup: &str| {
            format!(
                "[[skin]]
setup = \"{setup}\"
file = \"skin/body.gltf\"
{CREDIT}"
            )
        };
        let mut bottom_files = model_files("tree");
        bottom_files.extend(skin_files("a.png", [200, 0, 0, 255]));
        write_pack(
            &bottom,
            &format!(
                "[pack]
name = \"Bottom\"
format = 1
                 [[model]]
id = \"0x02000258\"
{CREDIT}[[model.lod]]
file = \"tree/lod0.gltf\"
{}{}[keep]
weenies = [7, 237]
",
                skin("0x02000001"),
                skin("0x0200004E").replace("skin/body.gltf", "skin/other.gltf")
            ),
            &bottom_files,
        );
        std::fs::copy(
            bottom.join("skin/body.gltf"),
            bottom.join("skin/other.gltf"),
        )
        .expect("a second body");
        let top_files = skin_files("b.png", [0, 0, 200, 255]);
        write_pack(
            &top,
            &format!(
                "[pack]
name = \"Top\"
format = 1
{}[keep]
weenies = [237, 19196]
launchers = true
",
                skin("0x02000001")
            ),
            &top_files,
        );
        let pack = ArtPack::open_stack(&[bottom.clone(), top.clone()]).expect("the stack opens");
        assert!(pack.problems.is_empty(), "{:?}", pack.problems);
        let setups: Vec<u32> = pack.skins.iter().map(|k| k.setup.0).collect();
        assert_eq!(
            setups,
            [0x0200_004E, 0x0200_0001],
            "the bottom pack's other body kept, its human taken by the top's"
        );
        // Every pack's kept weenies are kept, and launchers where any pack keeps them.
        assert!(pack.keep_launchers);
        assert_eq!(
            pack.keep.iter().copied().collect::<Vec<_>>(),
            [7, 237, 19196]
        );
        // Each body's picture is its own pack's, numbered past the pictures below it.
        let picture = |k: &PackSkin| {
            let i = k.primitives[0]
                .material
                .base_color_image
                .expect("a picture");
            pack.image_sources[i as usize].folder.clone()
        };
        assert_eq!(picture(&pack.skins[0]), Some(bottom.clone()));
        assert_eq!(picture(&pack.skins[1]), Some(top.clone()));
        let _ = (
            std::fs::remove_dir_all(&bottom),
            std::fs::remove_dir_all(&top),
        );
    }

    #[test]
    fn a_stack_of_one_pack_is_that_pack_and_a_pack_that_will_not_open_is_left_out() {
        let one = folder("one");
        write_pack(&one, MANIFEST, &model_files("tree"));
        let alone = ArtPack::open_path(&one).expect("the pack opens");
        let stacked = ArtPack::open_stack(std::slice::from_ref(&one)).expect("the stack opens");
        assert_eq!(
            (&stacked.name, &stacked.hash, &stacked.problems),
            (&alone.name, &alone.hash, &alone.problems)
        );
        assert_eq!(stacked.models, alone.models);
        assert_eq!(stacked.lighting, alone.lighting);

        let missing = one.join("no-such-pack");
        let with_missing =
            ArtPack::open_stack(&[missing.clone(), one.clone()]).expect("the stack opens");
        assert_eq!(with_missing.name, "Test");
        assert!(with_missing.has(DataId(0x0200_0258)));
        assert!(
            with_missing
                .problems
                .iter()
                .any(|p| p.starts_with(&missing.display().to_string())),
            "{:?}",
            with_missing.problems
        );
        assert!(
            with_missing
                .problems
                .iter()
                .any(|p| p.starts_with("Test: ") && p.contains("0x020005C9")),
            "the pack's own problems are said under its name: {:?}",
            with_missing.problems
        );
        assert_ne!(
            with_missing.hash, alone.hash,
            "a stack is named by its packs together"
        );
        assert!(ArtPack::open_stack(&[missing]).is_err());
        assert!(ArtPack::open_stack(&[]).is_err());
        let _ = std::fs::remove_dir_all(&one);
    }

    #[test]
    fn a_packed_pack_under_a_folder_pack_keeps_its_pictures_and_gives_way_where_the_folder_claims()
    {
        let (root, top) = (folder("packed"), folder("packed-top"));
        let files = files();
        let packed = packed::pack(MANIFEST, &mut |path| {
            files
                .get(path)
                .cloned()
                .ok_or_else(|| format!("{path}: missing"))
        })
        .expect("it packs");
        let file = root.join("bottom.dat");
        std::fs::write(&file, &packed.bytes).expect("the packed file");
        let tree = DataId(0x0200_0258);
        write_pack(
            &top,
            &format!(
                "[pack]\nname = \"Top\"\nformat = 1\n\
                 [[model]]\nid = \"0x02000258\"\n{CREDIT}[[model.lod]]\nfile = \"tree/lod0.gltf\"\n"
            ),
            &model_files("tree"),
        );
        let alone = ArtPack::open_path(&file).expect("the packed file opens");
        assert!(alone.has(tree));
        let under = ArtPack::open_stack(&[file.clone(), top.clone()]).expect("the stack opens");
        let model = under
            .models
            .iter()
            .find(|m| m.id == tree)
            .expect("the tree");
        assert_eq!(model.lods.len(), 1, "the top pack's tree, of one level");
        let i = model.lods[0].primitives[0]
            .material
            .base_color_image
            .expect("a picture");
        assert_eq!(under.image_sources[i as usize].folder, Some(top.clone()));
        let over = ArtPack::open_stack(&[top.clone(), file.clone()]).expect("the stack opens");
        let model = over.models.iter().find(|m| m.id == tree).expect("the tree");
        assert_eq!(model.lods.len(), 2, "the packed pack's tree, of two levels");
        let i = model.lods[0].primitives[0]
            .material
            .base_color_image
            .expect("a picture");
        assert_eq!(
            over.image_sources[i as usize].folder, None,
            "read as packed"
        );
        assert_eq!(over.images[i as usize], alone.images[0]);
        let _ = (
            std::fs::remove_dir_all(&root),
            std::fs::remove_dir_all(&top),
        );
    }

    #[test]
    fn a_stacks_lighting_takes_the_later_packs_keys_table_within_table() {
        assert_eq!(merged_lighting(None, None), None);
        assert_eq!(
            merged_lighting(Some("sun = 1.0\n".into()), None).as_deref(),
            Some("sun = 1.0\n")
        );
        assert_eq!(
            merged_lighting(None, Some("sun = 2.0\n".into())).as_deref(),
            Some("sun = 2.0\n")
        );
        let merged: toml::Table = merged_lighting(
            Some("sun = 1.0\ntint = 0.5\n[rainy]\nfog_density = 1.5\n".into()),
            Some("sun = [[0.0, 1.0], [12.0, 2.0]]\n[rainy]\nhaze = 0.3\n".into()),
        )
        .expect("merged")
        .parse()
        .expect("it reads");
        assert!(merged["sun"].is_array());
        assert_eq!(merged["tint"].as_float(), Some(0.5));
        assert_eq!(merged["rainy"]["fog_density"].as_float(), Some(1.5));
        assert_eq!(merged["rainy"]["haze"].as_float(), Some(0.3));
    }
}
