//! The classic interface's integer blits, as the shared overlay draws them: each command becomes
//! a batch of triangles over a texture this module uploads once, in drawing order, with the 3D
//! previews at their places in the list.
use crate::art::ClassicArt;
use crate::int::i32_from;
use crate::{Command, Screen, TextAlign};
use dereth_client_contract::overlay::{
    OverlayDepth, OverlayItem, OverlayMaterial, OverlaySampler, OverlaySpace, OverlayTexture,
    OverlayVertex, PreviewSpace,
};
use dereth_client_runtime::present::Presentation;
use dereth_primitives::{TextureData, TextureFormat};
use dereth_ui::region::Box2D;
use std::{borrow::Cow, collections::BTreeMap, error::Error, sync::Arc};

/// A texture this canvas uploaded.
type TextureSlot = OverlayTexture;
/// An image's colour key and the precision it is compared at.
type KeyedAs = (Option<[u8; 3]>, [u8; 3]);
/// A palette-indexed image's colours.
type Palette = Vec<[u8; 4]>;

#[derive(Clone)]
struct IndexedImage {
    width: u32,
    height: u32,
    indices: Vec<u16>,
}

impl IndexedImage {
    fn mirror_half(&mut self) {
        let mut indices = Vec::with_capacity(self.indices.len() * 2);
        if self.width > 0 {
            for row in self.indices.chunks(self.width as usize) {
                indices.extend_from_slice(row);
                indices.extend(row.iter().rev());
            }
        }
        self.width *= 2;
        self.indices = indices;
    }
}

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn keyed_layer(destination: &mut [u8], source: &[u8], width: u32, height: u32) {
    for y in 0..height.min(32) as usize {
        for x in 0..width.min(32) as usize {
            let s = (y * width as usize + x) * 4;
            let d = (y * 32 + x) * 4;
            let p = &source[s..s + 4];
            // Classic art keys out black; newer icons carry their transparency in alpha.
            if p[3] >= 128 && (p[0] >= 8 || p[1] >= 4 || p[2] >= 8) {
                destination[d..d + 4].copy_from_slice(p);
            }
        }
    }
}

fn expand_indices(indices: &[u16], palette: &[[u8; 4]]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(indices.len() * 4);
    for index in indices {
        let p = palette[*index as usize];
        let packed =
            (((p[0] as u16 >> 3) << 11) | ((p[1] as u16 >> 2) << 5) | (p[2] as u16 >> 3)).max(1);
        pixels.extend_from_slice(&[
            // Each channel is at most 252 after the shift.
            u8::try_from((packed & 31) << 3).unwrap_or(u8::MAX),
            u8::try_from(((packed >> 5) & 63) << 2).unwrap_or(u8::MAX),
            u8::try_from(((packed >> 11) & 31) << 3).unwrap_or(u8::MAX),
            255,
        ]);
    }
    pixels
}

#[cfg(test)]
mod indexed_tests {
    use super::*;
    #[test]
    fn item_layers_use_quantized_black_key_and_native_badge_extent() {
        let mut pixels = vec![20; 32 * 32 * 4];
        keyed_layer(&mut pixels, &[7, 3, 7, 255, 8, 0, 0, 255], 2, 1);
        assert_eq!(&pixels[..4], &[20; 4]);
        assert_eq!(&pixels[4..8], &[8, 0, 0, 255]);
        assert!(pixels[8..].iter().all(|v| *v == 20));
    }
    #[test]
    fn an_icon_pixel_transparent_in_alpha_leaves_the_background_showing() {
        let mut pixels = vec![20; 32 * 32 * 4];
        keyed_layer(&mut pixels, &[60, 60, 60, 0, 60, 60, 60, 255], 2, 1);
        assert_eq!(&pixels[..4], &[20; 4]);
        assert_eq!(&pixels[4..8], &[60, 60, 60, 255]);
    }
    /// Behaviour: chargen.tables.world-keys-and-costs-remain-authoritative
    #[test]
    fn world_eye_half_keeps_full_palette_indices_in_both_mirrored_halves() {
        let mut image = IndexedImage {
            width: 2,
            height: 2,
            indices: vec![256, 2047, 1, 300],
        };
        image.mirror_half();
        assert_eq!((image.width, image.height), (4, 2));
        assert_eq!(image.indices, [256, 2047, 2047, 256, 1, 300, 300, 1]);
        let mut colors = vec![[0, 0, 0, 255]; 2048];
        colors[2047] = [255, 255, 255, 255];
        assert_eq!(
            &expand_indices(&image.indices, &colors)[4..8],
            &[248, 252, 248, 255]
        );
    }
    #[test]
    fn palette_expansion_preserves_classic_565_black_sentinel() {
        let palette = [[0, 0, 0, 255], [255, 255, 255, 255], [17, 33, 65, 255]];
        assert_eq!(
            expand_indices(&[2, 0, 1], &palette),
            [64, 32, 16, 255, 8, 0, 0, 255, 248, 252, 248, 255]
        );
    }
}

#[derive(Clone)]
struct Image {
    width: u32,
    height: u32,
    rgba_file: String,
}
#[derive(Clone)]
struct Glyph {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    advance: i32,
    bearing_x: i32,
    bearing_y: i32,
}
#[derive(Clone)]
struct Font {
    width: u32,
    height: u32,
    rgba_file: String,
    baseline: i32,
    line_height: i32,
    /// The characters below U+0100, by code point; every text draw and measure looks here first.
    low: Vec<Option<Glyph>>,
    /// The code page's characters above U+00FF.
    high: BTreeMap<u32, Glyph>,
}
impl Font {
    fn from_atlas(name: &str, atlas: &dereth_classic_dat::fonts::FontAtlas) -> Self {
        let mut low = vec![None; 256];
        let mut high = BTreeMap::new();
        for (c, g) in &atlas.glyphs {
            let glyph = Glyph {
                x: g.x.unsigned_abs(),
                y: g.y.unsigned_abs(),
                width: g.width.unsigned_abs(),
                height: g.height.unsigned_abs(),
                advance: g.advance,
                bearing_x: g.bearing_x,
                bearing_y: g.bearing_y,
            };
            match low.get_mut(*c as usize) {
                Some(slot) => *slot = Some(glyph),
                None => {
                    high.insert(*c, glyph);
                }
            }
        }
        Self {
            width: atlas.width,
            height: atlas.height,
            rgba_file: format!("font:{name}"),
            baseline: atlas.baseline,
            line_height: atlas.line_height,
            low,
            high,
        }
    }
    fn exact(&self, c: u32) -> Option<&Glyph> {
        match self.low.get(c as usize) {
            Some(slot) => slot.as_ref(),
            None => self.high.get(&c),
        }
    }
    /// The character's glyph, or the question mark's for a character the font lacks.
    fn glyph(&self, c: char) -> Option<&Glyph> {
        self.exact(c as u32).or_else(|| self.exact(63))
    }
    fn advance(&self, c: char) -> i32 {
        self.glyph(c).map_or(0, |g| g.advance)
    }
}
/// The images and fonts a screen can name: the classic portal's, and the icons decoded from the
/// active game data at run time.
struct Manifest {
    art: Arc<ClassicArt>,
    assets: BTreeMap<String, Image>,
    fonts: Arc<BTreeMap<String, Arc<Font>>>,
}
impl Manifest {
    fn new(art: Arc<ClassicArt>) -> Self {
        let fonts = art
            .fonts()
            .iter()
            .map(|(name, atlas)| (name.clone(), Arc::new(Font::from_atlas(name, atlas))))
            .collect();
        Self {
            art,
            assets: BTreeMap::new(),
            fonts: Arc::new(fonts),
        }
    }
    fn image(&self, did: &str) -> Option<Image> {
        if let Some(image) = self.assets.get(did) {
            return Some(image.clone());
        }
        // "BASE+COLOUR": the base image with its pure white pixels taken from the colour image.
        if let Some((base, _)) = did.split_once('+') {
            let image = self.image(base)?;
            return Some(Image {
                rgba_file: did.to_owned(),
                ..image
            });
        }
        let id = u32::from_str_radix(did, 16).ok()?;
        let image = self.art.image(id)?;
        Some(Image {
            width: image.width,
            height: image.height,
            rgba_file: format!("{id:08X}"),
        })
    }
    fn contains(&self, did: &str) -> bool {
        self.image(did).is_some()
    }
}
/// Replace every pure white pixel of `base` (compared at 16-bit colour depth) with the pixel at
/// the same place in `colour`, the way the selection marks take their colour.
fn recolour_white(base: &mut [u8], colour: &[u8]) {
    for (p, c) in base
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(colour.as_chunks::<4>().0)
    {
        if p[0] >= 248 && p[1] >= 252 && p[2] >= 248 {
            p[..3].copy_from_slice(&c[..3]);
        }
    }
}
/// Measurements shared with the canvas that owns these decoded fonts.
#[derive(Clone, Default)]
pub struct FontMetrics(Arc<BTreeMap<String, Arc<Font>>>);
impl std::fmt::Debug for FontMetrics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("FontMetrics")
            .field(&self.0.keys().collect::<Vec<_>>())
            .finish()
    }
}
impl FontMetrics {
    pub fn line_height(&self, font: &str) -> Option<i32> {
        self.0.get(font).map(|f| f.line_height)
    }
    /// How far below a line's top its text stands on.
    pub fn baseline(&self, font: &str) -> Option<i32> {
        self.0.get(font).map(|f| f.baseline)
    }
    /// Metrics for one font named `name` whose every printable character is `advance` pixels
    /// wide, for tests that place text by its widths.
    #[cfg(test)]
    pub(crate) fn fixed(name: &str, advance: i32, line_height: i32, baseline: i32) -> Self {
        let mut low = vec![None; 256];
        for slot in low.iter_mut().skip(32) {
            *slot = Some(Glyph {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                advance,
                bearing_x: 0,
                bearing_y: 0,
            });
        }
        let font = Font {
            width: 1,
            height: 1,
            rgba_file: String::new(),
            baseline,
            line_height,
            low,
            high: BTreeMap::new(),
        };
        Self(Arc::new(BTreeMap::from([(
            name.to_owned(),
            Arc::new(font),
        )])))
    }
    pub fn text_width(&self, font: &str, text: &str) -> Option<i32> {
        self.0.get(font).map(|f| measure(f, text))
    }
    pub fn text_height(&self, font: &str, text: &str, width: i32) -> Option<i32> {
        self.0
            .get(font)
            .map(|f| i32_from(text_lines(f, text, width, true).len()) * f.line_height)
    }
    pub fn rich_text_height(&self, font: &str, runs: &[crate::TextRun], width: i32) -> Option<i32> {
        self.0
            .get(font)
            .map(|f| i32_from(rich_lines(f, runs, width, true).len()) * f.line_height)
    }
}

pub struct Canvas {
    runtime_pixels: BTreeMap<String, Vec<u8>>,
    world_indexed: BTreeMap<String, IndexedImage>,
    manifest: Manifest,
    /// Uploaded images and font sheets by file, then by colour key and key precision.
    textures: BTreeMap<String, BTreeMap<KeyedAs, TextureSlot>>,
    /// Composed item icons by recipe.
    item_icons: std::collections::HashMap<crate::item_art::Recipe, TextureSlot>,
    /// Palette-indexed images by image and palette.
    indexed: BTreeMap<String, Vec<(Palette, TextureSlot)>>,
    /// Composed spell icons by icon, raw power and flags.
    spells: BTreeMap<(u32, u32, u32, bool), TextureSlot>,
    size: (u32, u32),
    white: Option<TextureSlot>,
    /// The next texture key this canvas hands out.
    next_key: u64,
    /// This frame's overlay, built outside the frame bracket and drawn inside it.
    items: Vec<OverlayItem>,
    /// The command whose items' start is marked, and where they start this frame.
    split_at: Option<usize>,
    split_item: Option<usize>,
    /// The pointer's first command, and where its items start this frame.
    pointer_at: Option<usize>,
    pointer_item: Option<usize>,
    /// The items before this one are closed: a batch drawn after a mark never joins one drawn
    /// before it, so what is drawn at the mark from elsewhere stands between them.
    closed: usize,
}
impl std::fmt::Debug for Canvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Canvas")
            .field("size", &self.size)
            .field("textures", &self.textures.len())
            .finish_non_exhaustive()
    }
}

impl Canvas {
    fn read_pixels(&self, file: &str) -> Result<Vec<u8>> {
        if let Some(pixels) = self.runtime_pixels.get(file) {
            return Ok(pixels.clone());
        }
        if let Some(name) = file.strip_prefix("font:") {
            return Ok(self
                .manifest
                .art
                .fonts()
                .get(name)
                .ok_or_else(|| format!("missing font {name}"))?
                .rgba
                .clone());
        }
        if let Some((base, colour)) = file.split_once('+') {
            let mut pixels = self.read_pixels(base)?;
            let colour = self.read_pixels(colour)?;
            recolour_white(&mut pixels, &colour);
            return Ok(pixels);
        }
        let id = u32::from_str_radix(file, 16)?;
        Ok(self
            .manifest
            .art
            .image(id)
            .ok_or_else(|| format!("missing image {file}"))?
            .rgba
            .clone())
    }
    /// Static theme art comes from the classic bundle. Dynamic model icons may
    /// belong to the active dat set and are decoded without changing its tables.
    pub fn load_runtime_images(
        &mut self,
        screen: &Screen,
        store: &dereth_dat::RetailDatStore,
    ) -> Result<()> {
        let lookup = dereth_assets::texture_lookup::TextureLookup::new(store, 0);
        for command in &screen.commands {
            if let Command::IndexedImage { did, .. } = command {
                let Some(key) = did.strip_prefix("world:") else {
                    continue;
                };
                if self.world_indexed.contains_key(did) {
                    continue;
                }
                let (key, mirror) = key
                    .strip_suffix("-mirror")
                    .map_or((key, false), |v| (v, true));
                let id = dereth_primitives::DataId(u32::from_str_radix(key, 16)?);
                let (_, surface, bytes) = lookup.resolve(id)?;
                let payload = surface.payload(&bytes).ok_or("missing face pixels")?;
                let indices: Vec<u16> = match surface.format {
                    dereth_assets::material::PFID_P8 => {
                        payload.iter().copied().map(u16::from).collect()
                    }
                    dereth_assets::material::PFID_INDEX16 => payload
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|v| u16::from_le_bytes([v[0], v[1]]))
                        .collect(),
                    _ => return Err("creation face texture is not indexed".into()),
                };
                let mut texture = IndexedImage {
                    width: surface.width,
                    height: surface.height,
                    indices,
                };
                if mirror {
                    texture.mirror_half();
                }
                self.world_indexed.insert(did.clone(), texture);
            }
            if let Command::Image { did, .. } = command {
                if let Some(raw) = did.strip_prefix("world:") {
                    if self.manifest.assets.contains_key(did) {
                        continue;
                    }
                    let id = dereth_primitives::DataId(u32::from_str_radix(raw, 16)?);
                    if id.0 == 0 {
                        continue;
                    }
                    let decoded = dereth_scene::textures::TextureStore::new(store).bgra8(id)?;
                    let pixels = decoded
                        .pixels
                        .into_iter()
                        .flat_map(|[b, g, r, a]| [r, g, b, a])
                        .collect();
                    let file = format!("active-dat:{did}");
                    self.runtime_pixels.insert(file.clone(), pixels);
                    self.manifest.assets.insert(
                        did.clone(),
                        Image {
                            width: decoded.width,
                            height: decoded.height,
                            rgba_file: file,
                        },
                    );
                }
            }
        }
        let mut ids = std::collections::BTreeSet::new();
        for command in &screen.commands {
            match command {
                Command::Image { did, .. }
                    if !did.starts_with("world:") && !self.manifest.contains(did) =>
                {
                    ids.insert(u32::from_str_radix(did, 16)?);
                }
                Command::ItemIcon { recipe, .. } => {
                    ids.extend(
                        [
                            recipe.background,
                            recipe.underlay,
                            recipe.icon,
                            recipe.overlay,
                            Some(recipe.effects),
                            recipe.badge,
                        ]
                        .into_iter()
                        .flatten(),
                    );
                }
                Command::SpellIcon { icon, .. } => {
                    ids.insert(*icon);
                }
                _ => {}
            }
        }
        let textures = dereth_scene::textures::TextureStore::new(store);
        for id in ids {
            let key = format!("{id:08X}");
            if id == 0 || self.manifest.contains(&key) {
                continue;
            }
            let decoded = textures.bgra8(dereth_primitives::DataId(id))?;
            let pixels = decoded
                .pixels
                .into_iter()
                .flat_map(|[b, g, r, a]| [r, g, b, a])
                .collect();
            let file = format!("active-dat:{key}");
            self.runtime_pixels.insert(file.clone(), pixels);
            self.manifest.assets.insert(
                key,
                Image {
                    width: decoded.width,
                    height: decoded.height,
                    rgba_file: file,
                },
            );
        }
        Ok(())
    }
    fn item_texture<P: Presentation + ?Sized>(
        &mut self,
        gpu: &mut P,
        recipe: &crate::item_art::Recipe,
    ) -> Result<TextureSlot> {
        if let Some(slot) = self.item_icons.get(recipe) {
            return Ok(*slot);
        }
        let read = |id: u32| -> Result<(u32, u32, Vec<u8>)> {
            let asset = self
                .manifest
                .image(&format!("{id:08X}"))
                .ok_or_else(|| format!("missing item art {id:08X}"))?;
            let pixels = self.read_pixels(&asset.rgba_file)?;
            if pixels.len() != (asset.width * asset.height * 4) as usize {
                return Err(format!("wrong item art size {id:08X}").into());
            }
            Ok((asset.width, asset.height, pixels))
        };
        let mut pixels = vec![0; 32 * 32 * 4];
        for id in [
            recipe.background,
            recipe.underlay,
            recipe.icon,
            recipe.overlay,
        ]
        .into_iter()
        .flatten()
        {
            let (w, h, source) = read(id)?;
            keyed_layer(&mut pixels, &source, w, h);
        }
        if recipe.icon.is_some() {
            let (w, h, effects) = read(recipe.effects)?;
            if w != 32 || h != 32 {
                return Err("item effects must be 32x32".into());
            }
            for (p, e) in pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(effects.as_chunks::<4>().0)
            {
                if p[0] >= 248 && p[1] >= 252 && p[2] >= 248 {
                    *p = *e;
                }
            }
        }
        if let Some(id) = recipe.badge {
            let (w, h, source) = read(id)?;
            keyed_layer(&mut pixels, &source, w, h);
        }
        for p in pixels.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        let slot = self.upload(
            gpu,
            &TextureData {
                width: 32,
                height: 32,
                format: TextureFormat::Bgra8,
                levels: vec![pixels],
            },
        )?;
        self.item_icons.insert(recipe.clone(), slot);
        Ok(slot)
    }
    fn indexed_texture<P: Presentation + ?Sized>(
        &mut self,
        gpu: &mut P,
        did: &str,
        palette: &[[u8; 4]],
    ) -> Result<TextureSlot> {
        if !matches!(palette.len(), 256 | 2048) {
            return Err("indexed image needs 256 or 2048 palette entries".into());
        }
        if let Some((_, slot)) = self
            .indexed
            .get(did)
            .and_then(|known| known.iter().find(|(p, _)| p == palette))
        {
            return Ok(*slot);
        }
        let asset = self
            .world_indexed
            .get(did)
            .cloned()
            .or_else(|| {
                self.manifest
                    .art
                    .indexed_texture(did)
                    .map(|v| IndexedImage {
                        width: v.width,
                        height: v.height,
                        indices: v.indices.into_iter().map(u16::from).collect(),
                    })
            })
            .ok_or_else(|| format!("missing indexed image {did}"))?;
        let indices = &asset.indices;
        if indices.len() != asset.width as usize * asset.height as usize {
            return Err(format!("wrong indexed image size: {did}").into());
        }
        if indices.iter().any(|&i| usize::from(i) >= palette.len()) {
            return Err(format!("palette index outside table: {did}").into());
        }
        let pixels = expand_indices(indices, palette);
        let slot = self.upload(
            gpu,
            &TextureData {
                width: asset.width,
                height: asset.height,
                format: TextureFormat::Bgra8,
                levels: vec![pixels],
            },
        )?;
        self.indexed
            .entry(did.to_owned())
            .or_default()
            .push((palette.to_vec(), slot));
        Ok(slot)
    }
    fn spell_texture<P: Presentation + ?Sized>(
        &mut self,
        gpu: &mut P,
        icon: u32,
        power: u32,
        bits: u32,
        transparent: bool,
    ) -> Result<TextureSlot> {
        let key = (icon, power, bits, transparent);
        if let Some(slot) = self.spells.get(&key) {
            return Ok(*slot);
        }
        let pixels = self.spell_pixels(icon, power, bits, transparent)?;
        let slot = self.upload(
            gpu,
            &TextureData {
                width: 32,
                height: 32,
                format: TextureFormat::Bgra8,
                levels: vec![pixels],
            },
        )?;
        self.spells.insert(key, slot);
        Ok(slot)
    }
    fn spell_pixels(&self, icon: u32, power: u32, bits: u32, transparent: bool) -> Result<Vec<u8>> {
        let read = |id: u32| -> Result<Vec<u8>> {
            let asset = self
                .manifest
                .image(&format!("{id:08X}"))
                .ok_or_else(|| format!("missing spell art {id:08X}"))?;
            if asset.width != 32 || asset.height != 32 {
                return Err(format!("spell art {id:08X} is not32x32").into());
            }
            self.read_pixels(&asset.rgba_file)
        };
        let layers = dereth_presentation::spell::SpellIconLayers::new(power, bits);
        let background = match layers.power {
            1..=6 => 0x060013f3 + layers.power,
            7 => 0x060013f6,
            8 => 0x06001f63,
            _ => 0,
        };
        let mut pixels = if background == 0 {
            vec![0; 32 * 32 * 4]
        } else {
            read(background)?
        };
        if transparent {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                if pixel[..3] == [0, 0, 0] {
                    pixel[3] = 0;
                }
            }
        }
        let raw = read(icon)?;
        let reverse = if layers.reversed {
            Some(read(0x060013f2)?)
        } else {
            None
        };
        for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let source = &raw[i * 4..i * 4 + 4];
            if source[0] >= 248 && source[1] >= 252 && source[2] >= 248 {
                if let Some(reverse) = &reverse {
                    p.copy_from_slice(&reverse[i * 4..i * 4 + 4]);
                } else {
                    *p = [10, 10, 10, 255];
                }
            } else if source[0] >= 8 || source[1] >= 4 || source[2] >= 8 {
                p.copy_from_slice(source);
            }
        }
        let badge = match layers.badge {
            Some(dereth_presentation::spell::SpellBadge::Fellowship) => Some(0x060030d7),
            Some(dereth_presentation::spell::SpellBadge::SelfTargeted) => Some(0x060013f3),
            None => None,
        };
        if let Some(badge) = badge {
            let badge = read(badge)?;
            for (p, b) in pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(badge.as_chunks::<4>().0)
            {
                if b[0] >= 8 || b[1] >= 4 || b[2] >= 8 {
                    *p = *b;
                }
            }
        }
        for p in pixels.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        Ok(pixels)
    }
    pub fn new(art: Arc<ClassicArt>, size: (u32, u32)) -> Result<Self> {
        if size.0 == 0 || size.1 == 0 || size.0 > 8192 || size.1 > 8192 {
            return Err("invalid screen dimensions".into());
        }
        let manifest = Manifest::new(art);
        Ok(Self {
            runtime_pixels: BTreeMap::new(),
            world_indexed: BTreeMap::new(),
            manifest,
            textures: BTreeMap::new(),
            item_icons: std::collections::HashMap::new(),
            indexed: BTreeMap::new(),
            spells: BTreeMap::new(),
            size,
            white: None,
            next_key: 1,
            items: Vec::new(),
            split_at: None,
            split_item: None,
            pointer_at: None,
            pointer_item: None,
            closed: 0,
        })
    }
    pub fn font_metrics(&self) -> FontMetrics {
        FontMetrics(Arc::clone(&self.manifest.fonts))
    }
    /// Forget every picture this canvas decoded from the data files or uploaded from them, after
    /// a data patch: the next screen that names one reads it again, from the files as they are
    /// now. The font sheets are the host's, not the files', and stay.
    pub fn forget_pictures<P: Presentation + ?Sized>(&mut self, present: &mut P) {
        let mut released = Vec::new();
        self.textures.retain(|file, keyed| {
            let keep = file.starts_with("font:");
            if !keep {
                released.extend(keyed.values().copied());
            }
            keep
        });
        released.extend(self.item_icons.drain().map(|(_, slot)| slot));
        released.extend(
            std::mem::take(&mut self.indexed)
                .into_values()
                .flatten()
                .map(|(_, slot)| slot),
        );
        released.extend(std::mem::take(&mut self.spells).into_values());
        for slot in released {
            let _ = present.overlay_release(slot);
        }
        self.manifest.assets.clear();
        self.runtime_pixels.clear();
        self.world_indexed.clear();
    }
    /// The presentation is another one, which holds nothing this canvas uploaded: the pictures and
    /// the font sheets go up again as the screens name them.
    pub fn forget_uploads(&mut self) {
        self.textures.clear();
        self.item_icons.clear();
        self.indexed.clear();
        self.spells.clear();
        self.white = None;
    }
    /// Take `land`, red, green, blue and alpha of `width` by `height`, as the map page's drawn land
    /// ([`crate::panels::services::world::DRAWN_LAND`]), in place of the one it had.
    pub fn set_drawn_land<P: Presentation + ?Sized>(
        &mut self,
        present: &mut P,
        (width, height): (u32, u32),
        rgba: Vec<u8>,
    ) {
        let name = crate::panels::services::world::DRAWN_LAND;
        for slot in self.textures.remove(name).unwrap_or_default().into_values() {
            let _ = present.overlay_release(slot);
        }
        self.runtime_pixels.insert(name.to_owned(), rgba);
        self.manifest.assets.insert(
            name.to_owned(),
            Image {
                width,
                height,
                rgba_file: name.to_owned(),
            },
        );
    }
    /// Whether the canvas holds the map page's drawn land.
    #[must_use]
    pub fn has_drawn_land(&self) -> bool {
        self.manifest
            .assets
            .contains_key(crate::panels::services::world::DRAWN_LAND)
    }
    pub fn resize(&mut self, size: (u32, u32)) {
        self.size = size;
    }
    /// Upload `data` under a new key of this canvas's own.
    fn upload<P: Presentation + ?Sized>(
        &mut self,
        present: &mut P,
        data: &TextureData,
    ) -> Result<TextureSlot> {
        let texture = OverlayTexture {
            space: OverlaySpace::Local,
            key: self.next_key,
        };
        self.next_key += 1;
        present.overlay_upload(texture, data)?;
        Ok(texture)
    }
    /// The one white texel the fills and highlights are drawn with.
    fn white<P: Presentation + ?Sized>(&mut self, present: &mut P) -> Result<TextureSlot> {
        if let Some(white) = self.white {
            return Ok(white);
        }
        let white = self.upload(
            present,
            &TextureData {
                width: 1,
                height: 1,
                format: TextureFormat::Bgra8,
                levels: vec![vec![255; 4]],
            },
        )?;
        self.white = Some(white);
        Ok(white)
    }
    /// Build this frame's overlay from `screen`, uploading whatever it newly needs; `previews`
    /// names the space and rectangle each preview marker draws. Run outside the frame bracket.
    ///
    /// # Errors
    /// A missing image or font, or the device refusing an upload.
    pub fn compose<P: Presentation + ?Sized>(
        &mut self,
        present: &mut P,
        screen: &Screen,
        previews: &dyn Fn(usize) -> Option<(PreviewSpace, [i32; 4])>,
    ) -> Result<()> {
        self.items.clear();
        if (screen.width, screen.height) != self.size {
            return Err("renderer/screen size mismatch".into());
        }
        self.split_item = None;
        self.pointer_item = None;
        self.closed = 0;
        let mut start = 0;
        for (at, command) in screen.commands.iter().enumerate() {
            if Some(at) == self.split_at || Some(at) == self.pointer_at {
                self.draw_prepared(present, &screen.commands[start..at])?;
                start = at;
                if Some(at) == self.split_at {
                    self.split_item = Some(self.items.len());
                }
                if Some(at) == self.pointer_at {
                    self.pointer_item = Some(self.items.len());
                }
                self.closed = self.items.len();
            }
            if let Command::Preview { index } = command {
                self.draw_prepared(present, &screen.commands[start..at])?;
                start = at + 1;
                if let Some((space, [x, y, w, h])) = previews(*index) {
                    self.items.push(OverlayItem::Preview {
                        space,
                        rect: dereth_primitives::Viewport {
                            x: x.max(0).unsigned_abs(),
                            y: y.max(0).unsigned_abs(),
                            width: w.max(0).unsigned_abs(),
                            height: h.max(0).unsigned_abs(),
                        },
                    });
                }
            }
        }
        self.draw_prepared(present, &screen.commands[start..])?;
        if self.split_item.is_none() && self.split_at.is_some() {
            self.split_item = Some(self.items.len());
        }
        if self.pointer_item.is_none() && self.pointer_at.is_some() {
            self.pointer_item = Some(self.items.len());
        }
        Ok(())
    }
    /// Mark command `at` of the next screen composed: [`Self::split`] answers where its items
    /// start, for what is drawn there from elsewhere.
    pub fn split_at(&mut self, at: Option<usize>) {
        self.split_at = at;
    }
    /// Where the items of the command [`Self::split_at`] marked start, in the last screen
    /// composed.
    #[must_use]
    pub fn split(&self) -> Option<usize> {
        self.split_item
    }
    /// Mark command `at` of the next screen composed as the pointer's first: [`Self::pointer`]
    /// answers where its items start.
    pub fn pointer_at(&mut self, at: Option<usize>) {
        self.pointer_at = at;
    }
    /// Where the pointer's items start, in the last screen composed.
    #[must_use]
    pub fn pointer(&self) -> Option<usize> {
        self.pointer_item
    }
    /// Draw preview space `space` into `rect` first, under everything else this frame.
    pub fn prepend_preview(&mut self, space: PreviewSpace, [x, y, w, h]: [i32; 4]) {
        for at in [&mut self.split_item, &mut self.pointer_item]
            .into_iter()
            .flatten()
        {
            *at += 1;
        }
        self.items.insert(
            0,
            OverlayItem::Preview {
                space,
                rect: dereth_primitives::Viewport {
                    x: x.max(0).unsigned_abs(),
                    y: y.max(0).unsigned_abs(),
                    width: w.max(0).unsigned_abs(),
                    height: h.max(0).unsigned_abs(),
                },
            },
        );
    }
    /// This frame's overlay, as [`Self::compose`] built it.
    #[must_use]
    pub fn items(&self) -> &[OverlayItem] {
        &self.items
    }
    fn texture<P: Presentation + ?Sized>(
        &mut self,
        gpu: &mut P,
        file: &str,
        width: u32,
        height: u32,
        key: Option<[u8; 3]>,
        key_bits: Option<[u8; 3]>,
    ) -> Result<TextureSlot> {
        let bits = key_bits.unwrap_or([8; 3]);
        if bits.iter().any(|b| *b == 0 || *b > 8) {
            return Err("invalid key precision".into());
        }
        if let Some(slot) = self.textures.get(file).and_then(|k| k.get(&(key, bits))) {
            return Ok(*slot);
        }
        let mut rgba = self.read_pixels(file)?;
        if rgba.len() != width as usize * height as usize * 4 {
            return Err(format!("wrong RGBA size: {file}").into());
        }
        for p in rgba.as_chunks_mut::<4>().0 {
            if key.is_some_and(|key| {
                (0..3).all(|i| (p[i] >> (8 - bits[i])) == (key[i] >> (8 - bits[i])))
            }) {
                p[3] = 0;
            }
            p.swap(0, 2);
        }
        let slot = self.upload(
            gpu,
            &TextureData {
                width,
                height,
                format: TextureFormat::Bgra8,
                levels: vec![rgba],
            },
        )?;
        self.textures
            .entry(file.to_owned())
            .or_default()
            .insert((key, bits), slot);
        Ok(slot)
    }

    fn submit(&mut self, texture: TextureSlot, vertices: &[OverlayVertex], invert: bool) {
        let material = if invert {
            OverlayMaterial::Invert
        } else {
            OverlayMaterial::Image
        };
        push_batch(&mut self.items, self.closed, material, texture, vertices);
    }

    fn draw_prepared<P: Presentation + ?Sized>(
        &mut self,
        gpu: &mut P,
        commands: &[Command],
    ) -> Result<()> {
        let commands = self.layout(commands)?;
        let (width, height) = (signed(self.size.0), signed(self.size.1));
        let whole = Box2D::from_xywh(0, 0, width, height);
        let mut vertices = Vec::new();
        for command in &commands {
            let command: &Command = command;
            let (x, y, w, h, clip) = match command {
                Command::Invert {
                    rect: [x, y, w, h],
                    clip,
                } => (*x, *y, (*w).max(0) as u32, (*h).max(0) as u32, *clip),
                Command::ItemIcon {
                    x,
                    y,
                    width,
                    height,
                    clip,
                    ..
                } => (*x, *y, *width, *height, *clip),
                Command::Preview { .. } => continue,
                Command::IndexedImage {
                    x,
                    y,
                    width,
                    height,
                    clip,
                    ..
                } => (*x, *y, *width, *height, *clip),
                Command::SpellIcon {
                    x,
                    y,
                    width,
                    height,
                    clip,
                    ..
                } => (*x, *y, *width, *height, *clip),
                Command::TextBox { .. } | Command::RichTextBox { .. } => {
                    unreachable!("text boxes expanded")
                }
                Command::Image {
                    x,
                    y,
                    width,
                    height,
                    clip,
                    ..
                } => (*x, *y, *width, *height, *clip),
                Command::Fill {
                    x,
                    y,
                    width,
                    height,
                    ..
                } => (*x, *y, *width, *height, None),
                Command::Text { x, y, clip, .. } => (*x, *y, self.size.0, self.size.1, *clip),
            };
            // Each command is clipped to its clip rectangle and the screen, and everything but
            // text to its own box as well.
            let clip = clip.unwrap_or([0, 0, width, height]);
            let parent = Box2D::from_xywh(
                clip[0],
                clip[1],
                (clip[2] - clip[0]).max(0),
                (clip[3] - clip[1]).max(0),
            )
            .intersect(&whole);
            let bounds = if matches!(command, Command::Text { .. }) {
                // A text pen is not a clip edge: italic/serif glyphs may extend
                // left of it, above the line, or beyond their advance width.
                parent
            } else {
                Box2D::from_xywh(x, y, signed(w), signed(h)).intersect(&parent)
            };
            vertices.clear();
            let texture = match command {
                Command::Invert { .. } => {
                    quad(
                        &mut vertices,
                        [x, y, w as i32, h as i32],
                        [0., 0., 1., 1.],
                        bounds,
                        0xffffffff,
                        self.size,
                    );
                    self.white(gpu)?
                }
                Command::ItemIcon { recipe, .. } => {
                    quad(
                        &mut vertices,
                        [x, y, w as i32, h as i32],
                        [0., 0., 1., 1.],
                        bounds,
                        0xffffffff,
                        self.size,
                    );
                    self.item_texture(gpu, recipe)?
                }
                Command::Preview { .. } => unreachable!(),
                Command::IndexedImage {
                    did,
                    palette,
                    flip_x,
                    ..
                } => {
                    quad(
                        &mut vertices,
                        [x, y, w as i32, h as i32],
                        if *flip_x {
                            [1., 0., 0., 1.]
                        } else {
                            [0., 0., 1., 1.]
                        },
                        bounds,
                        0xffffffff,
                        self.size,
                    );
                    self.indexed_texture(gpu, did, palette)?
                }
                Command::SpellIcon {
                    icon,
                    power,
                    bitfield,
                    transparent,
                    ..
                } => {
                    quad(
                        &mut vertices,
                        [x, y, w as i32, h as i32],
                        [0., 0., 1., 1.],
                        bounds,
                        0xffffffff,
                        self.size,
                    );
                    self.spell_texture(gpu, *icon, *power, *bitfield, *transparent)?
                }
                Command::TextBox { .. } | Command::RichTextBox { .. } => {
                    unreachable!("text boxes expanded")
                }
                Command::Image {
                    did,
                    color_key,
                    key_bits,
                    tile,
                    ..
                } => {
                    let image = self
                        .manifest
                        .image(did)
                        .ok_or_else(|| format!("missing image {did}"))?;
                    if *tile {
                        if image.width == 0 || image.height == 0 {
                            return Err("empty tile".into());
                        }
                        for dy in (0..h).step_by(image.height as usize) {
                            for dx in (0..w).step_by(image.width as usize) {
                                quad(
                                    &mut vertices,
                                    [
                                        x + dx as i32,
                                        y + dy as i32,
                                        image.width as i32,
                                        image.height as i32,
                                    ],
                                    [0., 0., 1., 1.],
                                    bounds,
                                    0xffffffff,
                                    self.size,
                                );
                            }
                        }
                    } else {
                        quad(
                            &mut vertices,
                            [x, y, w as i32, h as i32],
                            [0., 0., 1., 1.],
                            bounds,
                            0xffffffff,
                            self.size,
                        );
                    }
                    self.texture(
                        gpu,
                        &image.rgba_file,
                        image.width,
                        image.height,
                        *color_key,
                        *key_bits,
                    )?
                }
                Command::Fill { color, .. } => {
                    quad(
                        &mut vertices,
                        [x, y, w as i32, h as i32],
                        [0., 0., 1., 1.],
                        bounds,
                        *color,
                        self.size,
                    );
                    self.white(gpu)?
                }
                Command::Text {
                    text, font, color, ..
                } => {
                    let font = Arc::clone(
                        self.manifest
                            .fonts
                            .get(font)
                            .ok_or_else(|| format!("missing font {font}"))?,
                    );
                    let mut pen = x;
                    for ch in text.chars() {
                        let glyph = font
                            .glyph(ch)
                            .ok_or_else(|| format!("missing glyph U+{:04X}", ch as u32))?;
                        quad(
                            &mut vertices,
                            [
                                pen + glyph.bearing_x,
                                y + font.baseline + glyph.bearing_y,
                                glyph.width as i32,
                                glyph.height as i32,
                            ],
                            [
                                glyph.x as f32 / font.width as f32,
                                glyph.y as f32 / font.height as f32,
                                (glyph.x + glyph.width) as f32 / font.width as f32,
                                (glyph.y + glyph.height) as f32 / font.height as f32,
                            ],
                            bounds,
                            *color,
                            self.size,
                        );
                        pen += glyph.advance;
                    }
                    self.texture(gpu, &font.rgba_file, font.width, font.height, None, None)?
                }
            };
            self.submit(
                texture,
                &vertices,
                matches!(command, Command::Invert { .. }),
            );
        }
        Ok(())
    }

    pub fn text_width(&self, font: &str, text: &str) -> i32 {
        self.manifest
            .fonts
            .get(font)
            .map_or(0, |font| measure(font, text))
    }

    /// The commands with every text box broken into lines of text, and every image with no
    /// size given its own size; the rest are borrowed as they are.
    fn layout<'a>(&self, source: &'a [Command]) -> Result<Vec<Cow<'a, Command>>> {
        let mut out = Vec::with_capacity(source.len());
        for command in source {
            match command {
                Command::RichTextBox {
                    runs,
                    rect: [x, y, w, h],
                    font,
                    align,
                    wrap,
                    clip,
                } => {
                    let metrics = self
                        .manifest
                        .fonts
                        .get(font)
                        .ok_or_else(|| format!("missing font {font}"))?;
                    let bounds = box_bounds([*x, *y, *w, *h], *clip);
                    for (row, line) in rich_lines(metrics, runs, *w, *wrap).into_iter().enumerate()
                    {
                        let top = y + i32_from(row) * metrics.line_height;
                        if top >= y + h {
                            break;
                        }
                        let width: i32 = line.iter().map(|(c, _)| metrics.advance(*c)).sum();
                        let mut pen = x + match align {
                            TextAlign::Left => 0,
                            TextAlign::Center => (w - width) / 2,
                            TextAlign::Right => w - width,
                        };
                        let mut start = 0;
                        while start < line.len() {
                            let color = line[start].1;
                            let mut end = start + 1;
                            while end < line.len() && line[end].1 == color {
                                end += 1;
                            }
                            let text: String = line[start..end].iter().map(|(c, _)| *c).collect();
                            let advance = measure(metrics, &text);
                            out.push(Cow::Owned(Command::Text {
                                text,
                                x: pen,
                                y: top,
                                font: font.clone(),
                                color,
                                clip: Some(bounds),
                            }));
                            pen += advance;
                            start = end;
                        }
                    }
                }
                Command::TextBox {
                    text,
                    rect: [x, y, w, h],
                    font,
                    color,
                    align,
                    wrap,
                    clip,
                } => {
                    let metrics = self
                        .manifest
                        .fonts
                        .get(font)
                        .ok_or_else(|| format!("missing font {font}"))?;
                    let bounds = box_bounds([*x, *y, *w, *h], *clip);
                    for (row, line) in text_lines(metrics, text, *w, *wrap).into_iter().enumerate()
                    {
                        let top = y + i32_from(row) * metrics.line_height;
                        if top >= y + h {
                            break;
                        }
                        let width = measure(metrics, &line);
                        let left = x + match align {
                            TextAlign::Left => 0,
                            TextAlign::Center => (w - width) / 2,
                            TextAlign::Right => w - width,
                        };
                        out.push(Cow::Owned(Command::Text {
                            text: line,
                            x: left,
                            y: top,
                            font: font.clone(),
                            color: *color,
                            clip: Some(bounds),
                        }));
                    }
                }
                Command::Image {
                    did,
                    width: 0,
                    height: 0,
                    ..
                } => {
                    // An image with no size is drawn at its own size.
                    let mut command = command.clone();
                    if let (
                        Some(image),
                        Command::Image {
                            width: w,
                            height: h,
                            ..
                        },
                    ) = (self.manifest.image(did), &mut command)
                    {
                        *w = image.width;
                        *h = image.height;
                    }
                    out.push(Cow::Owned(command));
                }
                _ => out.push(Cow::Borrowed(command)),
            }
        }
        Ok(out)
    }
}

/// Add one command's triangles to the overlay. A command drawn with the same texture and
/// material as the one before it joins that batch, unless that batch is one of the first `closed`
/// items: the order on the screen is the same, and the device draws one batch, not two.
fn push_batch(
    items: &mut Vec<OverlayItem>,
    closed: usize,
    material: OverlayMaterial,
    texture: TextureSlot,
    vertices: &[OverlayVertex],
) {
    if vertices.is_empty() {
        return;
    }
    let open = items.len() > closed;
    if let Some(OverlayItem::Triangles {
        material: last_material,
        texture: last_texture,
        vertices: last_vertices,
        ..
    }) = items.last_mut().filter(|_| open)
    {
        if *last_material == material && *last_texture == texture {
            last_vertices.extend_from_slice(vertices);
            return;
        }
    }
    items.push(OverlayItem::Triangles {
        material,
        texture,
        sampler: OverlaySampler::POINT_CLAMP,
        depth: OverlayDepth::Over,
        vertices: vertices.to_vec(),
        clip: None,
    });
}

/// `v` as an `i32`, saturating at `i32::MAX`.
fn signed(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// A text box's clip: its own rectangle, inside the clip it was given.
fn box_bounds([x, y, w, h]: [i32; 4], clip: Option<[i32; 4]>) -> [i32; 4] {
    let bounds = [x, y, x + w, y + h];
    match clip {
        Some(c) => [
            bounds[0].max(c[0]),
            bounds[1].max(c[1]),
            bounds[2].min(c[2]),
            bounds[3].min(c[3]),
        ],
        None => bounds,
    }
}

fn measure(font: &Font, text: &str) -> i32 {
    text.chars().map(|c| font.advance(c)).sum()
}

fn rich_lines(
    font: &Font,
    runs: &[crate::TextRun],
    width: i32,
    wrap: bool,
) -> Vec<Vec<(char, u32)>> {
    let mut lines = vec![];
    let mut line: Vec<(char, u32)> = vec![];
    // The width of `line`, kept as characters are added and taken.
    let mut used = 0;
    for run in runs {
        for c in run.text.chars() {
            if c == '\r' {
                continue;
            }
            if c == '\n' {
                lines.push(std::mem::take(&mut line));
                used = 0;
                continue;
            }
            let advance = font.advance(c);
            if wrap && !line.is_empty() && used + advance > width {
                if let Some(space) = line.iter().rposition(|(c, _)| c.is_whitespace()) {
                    let tail = line.split_off(space + 1);
                    line.truncate(space);
                    lines.push(std::mem::replace(&mut line, tail));
                } else {
                    lines.push(std::mem::take(&mut line));
                }
                used = line.iter().map(|(c, _)| font.advance(*c)).sum();
            }
            if !(wrap && line.is_empty() && c == ' ') {
                line.push((c, run.color));
                used += advance;
            }
        }
    }
    lines.push(line);
    lines
}

fn text_lines(font: &Font, text: &str, width: i32, wrap: bool) -> Vec<String> {
    let mut lines = vec![];
    let space = font.advance(' ');
    for paragraph in text.split('\n') {
        if !wrap {
            lines.push(paragraph.trim_end_matches('\r').to_owned());
            continue;
        }
        let mut line = String::new();
        // The width of `line`, kept as characters are added.
        let mut used = 0;
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && used + space + measure(font, word) > width {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            if !line.is_empty() {
                line.push(' ');
                used += space;
            }
            for ch in word.chars() {
                let advance = font.advance(ch);
                if !line.is_empty() && used + advance > width {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }
                line.push(ch);
                used += advance;
            }
        }
        lines.push(line);
    }
    lines
}

fn quad(
    out: &mut Vec<OverlayVertex>,
    rect: [i32; 4],
    uv: [f32; 4],
    clip: Box2D,
    color: u32,
    size: (u32, u32),
) {
    let [x, y, w, h] = rect;
    if w <= 0 || h <= 0 {
        return;
    }
    let visible = Box2D::from_xywh(x, y, w, h).intersect(&clip);
    if !visible.is_valid() {
        return;
    }
    let u0 = uv[0] + (uv[2] - uv[0]) * (visible.x0 - x) as f32 / w as f32;
    let u1 = uv[0] + (uv[2] - uv[0]) * (visible.x1 + 1 - x) as f32 / w as f32;
    let v0 = uv[1] + (uv[3] - uv[1]) * (visible.y0 - y) as f32 / h as f32;
    let v1 = uv[1] + (uv[3] - uv[1]) * (visible.y1 + 1 - y) as f32 / h as f32;
    // These are integer DirectDraw/GDI destination edges. The ToD font helper's
    // D3D9 half-pixel adjustment does not apply to this modern blit submission.
    let left = 2.0 * visible.x0 as f32 / size.0 as f32 - 1.0;
    let right = 2.0 * (visible.x1 + 1) as f32 / size.0 as f32 - 1.0;
    let top = 1.0 - 2.0 * visible.y0 as f32 / size.1 as f32;
    let bottom = 1.0 - 2.0 * (visible.y1 + 1) as f32 / size.1 as f32;
    // The overlay draws its triangles counter-clockwise, at the depth the other interface uses.
    let vertex = |x, y, u, v| OverlayVertex {
        position: [x, y, 0.5],
        color,
        uv: [u, v],
    };
    let top_left = vertex(left, top, u0, v0);
    let top_right = vertex(right, top, u1, v0);
    let bottom_left = vertex(left, bottom, u0, v1);
    let bottom_right = vertex(right, bottom, u1, v1);
    out.extend_from_slice(&[
        top_left,
        bottom_left,
        bottom_right,
        bottom_right,
        top_right,
        top_left,
    ]);
}

#[cfg(test)]
mod layout_tests {
    //! Behaviour: none (the classic overlay's own batching and line breaking).
    use super::*;

    /// A font whose every character is `advance` pixels wide but the space, which is `space`.
    fn font(advance: i32, space: i32) -> Font {
        let mut low = vec![None; 256];
        for (c, slot) in low.iter_mut().enumerate().skip(32) {
            *slot = Some(Glyph {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                advance: if c == 32 { space } else { advance },
                bearing_x: 0,
                bearing_y: 0,
            });
        }
        Font {
            width: 1,
            height: 1,
            rgba_file: String::new(),
            baseline: 0,
            line_height: 10,
            low,
            high: BTreeMap::new(),
        }
    }

    #[test]
    fn control_edits_and_stack_labels_keep_their_own_font_metrics() {
        use crate::{
            control_host::ControlHost,
            panels::{rect, ItemEntry, PanelFrame},
            Command,
        };
        let metrics = |advance, height| {
            let mut f = font(advance, advance);
            f.line_height = height;
            FontMetrics(Arc::new(BTreeMap::from([("14-5".into(), Arc::new(f))])))
        };
        let a = metrics(4, 11);
        let b = metrics(9, 19);
        let mut frame = PanelFrame::new(120, 60);
        frame
            .edit("entry", rect(0, 0, 120, 40), "abcd", 20, false, true)
            .font = "14-5".into();
        let mut ah = ControlHost::new(a.clone());
        let mut bh = ControlHost::new(b.clone());
        let caret = |host: &mut ControlHost| {
            host.sync(&frame);
            host.focus_control("entry");
            host.place_caret("entry", 2);
            host.draw(&frame)
                .commands
                .into_iter()
                .find_map(|c| match c {
                    Command::Fill {
                        width: 1,
                        x,
                        height,
                        ..
                    } => Some((x, height)),
                    _ => None,
                })
                .expect("edit caret")
        };
        let ac = caret(&mut ah);
        let bc = caret(&mut bh);
        assert_eq!(bc.0 - ac.0, 10);
        assert_eq!((ac.1, bc.1), (11, 19));
        bh.set_fonts(metrics(12, 23));
        assert_ne!(caret(&mut bh), bc);
        assert_eq!(caret(&mut ah), ac);
        let stack = |fonts: &FontMetrics| {
            let mut frame = PanelFrame::new(36, 36);
            let mut entry = ItemEntry::empty();
            entry.id = dereth_primitives::ObjectId(1);
            entry.amount = Some(12);
            crate::item_art::paint(fonts, &mut frame, &entry, rect(0, 0, 36, 36), true, None);
            frame
                .screen
                .commands
                .into_iter()
                .find_map(|c| match c {
                    Command::Text {
                        text,
                        x,
                        color: 0xffd2d2c8,
                        ..
                    } if text == "12" => Some(x),
                    _ => None,
                })
                .expect("stack label")
        };
        assert_eq!((stack(&a), stack(&b)), (25, 15));
        drop(bh);
        assert_eq!(caret(&mut ah), ac);
        assert_eq!(stack(&a), 25);
    }

    /// The canvas marks where the modal box's items and the pointer's start, each at its own
    /// command and in a batch of its own (one of the same texture before a mark is not joined
    /// across it), and a preview put first moves both marks along.
    #[test]
    #[cfg_attr(not(feature = "retail-dats"), ignore = "reads installed interface art")]
    fn a_composed_screen_marks_where_the_modal_box_and_the_pointer_begin() {
        use dereth_classic_dat::fonts::{FontAtlas, FontSource, FontSpec};
        struct NoFonts;
        impl FontSource for NoFonts {
            fn rasterize(&self, _: &FontSpec) -> std::result::Result<FontAtlas, String> {
                Ok(FontAtlas::default())
            }
        }
        let portal = std::path::PathBuf::from(
            std::env::var_os("DERETH_CLASSIC_PORTAL").expect("interface portal"),
        );
        let art = Arc::new(
            ClassicArt::new(
                dereth_classic_dat::ClassicPortal::open(&portal).unwrap(),
                &NoFonts,
            )
            .unwrap(),
        );
        let mut canvas = Canvas::new(art, (64, 64)).unwrap();
        let fill = |x| Command::Fill {
            x,
            y: 0,
            width: 4,
            height: 4,
            color: 0xFF80_8080,
        };
        let screen = Screen {
            width: 64,
            height: 64,
            commands: vec![fill(0), fill(8), fill(16), fill(24)],
        };
        let mut present = dereth_client_runtime::present::NullPresentation::new(64, 64);
        canvas.split_at(Some(1));
        canvas.pointer_at(Some(3));
        canvas.compose(&mut present, &screen, &|_| None).unwrap();
        let (at, pointer, len) = (
            canvas.split().expect("the modal mark"),
            canvas.pointer().expect("the pointer mark"),
            canvas.items().len(),
        );
        assert!(
            0 < at && at < pointer && pointer < len,
            "{at} {pointer} {len}"
        );
        canvas.prepend_preview(PreviewSpace::Portal, [0, 0, 8, 8]);
        assert_eq!(
            (canvas.split(), canvas.pointer()),
            (Some(at + 1), Some(pointer + 1))
        );
        canvas.pointer_at(None);
        canvas.compose(&mut present, &screen, &|_| None).unwrap();
        assert_eq!(canvas.pointer(), None, "no pointer marked");
    }

    #[test]
    #[cfg_attr(not(feature = "retail-dats"), ignore = "reads installed interface art")]
    fn canvases_and_resource_metrics_keep_each_supplied_art_font_source() {
        use dereth_classic_dat::fonts::{FontAtlas, FontSource, FontSpec, Glyph};
        struct Source(i32);
        impl FontSource for Source {
            fn rasterize(&self, _: &FontSpec) -> std::result::Result<FontAtlas, String> {
                Ok(FontAtlas {
                    width: 1,
                    height: 1,
                    rgba: vec![255; 4],
                    line_height: self.0 + 8,
                    glyphs: (32..127)
                        .map(|c| {
                            (
                                c,
                                Glyph {
                                    advance: self.0,
                                    width: 1,
                                    height: 1,
                                    ..Default::default()
                                },
                            )
                        })
                        .collect(),
                    ..Default::default()
                })
            }
        }
        let portal = std::path::PathBuf::from(
            std::env::var_os("DERETH_CLASSIC_PORTAL").expect("interface portal"),
        );
        let create = |advance| {
            let art = Arc::new(
                ClassicArt::new(
                    dereth_classic_dat::ClassicPortal::open(&portal).unwrap(),
                    &Source(advance),
                )
                .unwrap(),
            );
            let canvas = Canvas::new(Arc::clone(&art), (800, 600)).unwrap();
            let mut resources = crate::resources::Resources::new(
                art,
                Err("World creation tables unavailable".into()),
                None,
            );
            resources.fonts = canvas.font_metrics();
            assert!(Arc::ptr_eq(&resources.fonts.0, &canvas.manifest.fonts));
            (canvas, resources)
        };
        let (a, ar) = create(4);
        let (b, br) = create(9);
        assert!(!Arc::ptr_eq(
            ar.art.as_ref().unwrap(),
            br.art.as_ref().unwrap()
        ));
        assert_eq!(ar.fonts.text_width("16-7", "abc"), Some(12));
        assert_eq!(br.fonts.text_width("16-7", "abc"), Some(27));
        assert_eq!(a.text_width("16-7", "abc"), 12);
        assert_eq!(b.text_width("16-7", "abc"), 27);
        let rebuilt = Canvas::new(Arc::clone(br.art.as_ref().unwrap()), (1024, 768)).unwrap();
        assert_eq!(rebuilt.font_metrics().line_height("16-7"), Some(17));
        assert_eq!(ar.fonts.line_height("16-7"), Some(12));
        drop((b, rebuilt, br));
        assert_eq!(a.text_width("16-7", "abc"), 12);
        assert_eq!(ar.fonts.text_width("16-7", "abc"), Some(12));
    }

    #[test]
    fn a_character_the_font_lacks_measures_as_its_question_mark() {
        let f = font(5, 3);
        assert_eq!(measure(&f, "ab c"), 18);
        assert_eq!(measure(&f, "\u{4E00}"), 5);
    }

    #[test]
    fn text_wraps_at_words_and_breaks_a_word_longer_than_the_line() {
        let f = font(5, 5);
        assert_eq!(
            text_lines(&f, "one two three", 40, true),
            ["one two", "three"]
        );
        assert_eq!(
            text_lines(&f, "abcdefghij", 20, true),
            ["abcd", "efgh", "ij"]
        );
        assert_eq!(text_lines(&f, "a b\nc", 100, true), ["a b", "c"]);
        assert_eq!(
            text_lines(&f, "one two three\r", 10, false),
            ["one two three"]
        );
    }

    #[test]
    fn coloured_text_wraps_at_its_last_space_and_keeps_each_character_s_colour() {
        let f = font(5, 5);
        let runs = [
            crate::TextRun {
                text: "red ".into(),
                color: 1,
            },
            crate::TextRun {
                text: "green blue".into(),
                color: 2,
            },
        ];
        let lines: Vec<String> = rich_lines(&f, &runs, 50, true)
            .iter()
            .map(|l| l.iter().map(|(c, _)| *c).collect())
            .collect();
        assert_eq!(lines, ["red green", "blue"]);
        let first = &rich_lines(&f, &runs, 50, true)[0];
        assert_eq!(first[0].1, 1);
        assert_eq!(first[4].1, 2);
        let lines: Vec<usize> = rich_lines(&f, &runs, 50, false)
            .iter()
            .map(Vec::len)
            .collect();
        assert_eq!(lines, [14]);
    }

    #[test]
    fn neighbouring_commands_with_one_texture_draw_as_one_batch_in_order() {
        let a = OverlayTexture {
            space: OverlaySpace::Local,
            key: 1,
        };
        let b = OverlayTexture {
            space: OverlaySpace::Local,
            key: 2,
        };
        let v = |x: f32| {
            vec![
                OverlayVertex {
                    position: [x, 0.0, 0.5],
                    color: 0,
                    uv: [0.0, 0.0],
                };
                6
            ]
        };
        let mut items = Vec::new();
        push_batch(&mut items, 0, OverlayMaterial::Image, a, &v(1.0));
        push_batch(&mut items, 0, OverlayMaterial::Image, a, &v(2.0));
        push_batch(&mut items, 0, OverlayMaterial::Image, a, &[]);
        push_batch(&mut items, 0, OverlayMaterial::Invert, a, &v(3.0));
        push_batch(&mut items, 0, OverlayMaterial::Image, b, &v(4.0));
        push_batch(&mut items, 0, OverlayMaterial::Image, a, &v(5.0));
        let batches: Vec<(u64, Vec<f32>)> = items
            .iter()
            .map(|item| match item {
                OverlayItem::Triangles {
                    texture, vertices, ..
                } => (
                    texture.key,
                    vertices.iter().step_by(6).map(|v| v.position[0]).collect(),
                ),
                OverlayItem::Preview { .. } => unreachable!(),
            })
            .collect();
        assert_eq!(
            batches,
            [
                (1, vec![1.0, 2.0]),
                (1, vec![3.0]),
                (2, vec![4.0]),
                (1, vec![5.0])
            ]
        );
    }
}

#[cfg(test)]
#[path = "../tests/spell_icons.rs"]
mod spell_tests;
