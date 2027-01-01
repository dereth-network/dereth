//! Borrowed pictures, textures and palettes in the layout of other files than they are from.
//!
//! The files before Throne of Destiny hold 256 colors in a palette and 8 bits a pixel in a picture
//! that uses one; the later ones hold 2,048 and 16 bits. Color `i` of the older is the eight from
//! `8 * i` on of the later, which is how the game's own pictures went from one to the other, and how
//! a color scheme's ranges are counted in both. So an older palette says each color eight times in
//! the later files.
//!
//! The other way colors are lost, and how few depends on whether anything recolors the picture.
//! Where something may, eight colors become one ([`older_palette`]), what they are on the whole by
//! how often the pictures use each: no range moves, and any other palette can be laid in it as
//! before. Where nothing does, the picture gets a palette of its own with the 256 colors that suit
//! it ([`fitted`]), which is hardly ever to be told from what it was.

use std::collections::BTreeMap;

use dereth_assets::material::{PFID_CUSTOM_B8G8R8, PFID_INDEX16, PFID_P8};
use dereth_assets::{AssetError, RenderSurface, SurfaceTexture};
use dereth_primitives::{DataId, EraId};
use dereth_render_cpu::palette::ExpandedPalette;
use dereth_render_cpu::pixel_format::PixelFormatId;
use dereth_render_cpu::texture::SourcePixels;
use dereth_render_cpu::texture::{block_source_format, decode_block_chain, decode_surface};

use super::thing::Image;
use crate::pictures::{texture_holding, Rgba};

/// How many of a later palette's colors one of an older is.
const SCALE: u16 = 8;
/// The colors of an older palette.
const OLDER: usize = 256;

const PFID_R8G8B8: u32 = 20;
const PFID_A8R8G8B8: u32 = 21;
/// The category the later files give a picture of the interface, an item's icon among them.
const INTERFACE: u32 = 6;
/// The category most textures of a body have there.
const BODY: u32 = 4;
/// The sides of an icon.
const ICON: u32 = 32;

/// How often pictures use each color of a later palette.
#[derive(Clone, Debug, Default)]
pub(super) struct Used(Vec<u64>);

impl Used {
    /// Adds the pixels of `i`, when it is a later picture in a palette.
    pub fn add(&mut self, i: &Image) {
        if i.head.format == PFID_INDEX16 {
            self.0.resize(OLDER * usize::from(SCALE), 0);
            for n in numbers(&i.pixels) {
                if let Some(count) = self.0.get_mut(usize::from(n)) {
                    *count += 1;
                }
            }
        }
    }
}

/// The color that `all`, each so many times, are on the whole.
fn middle(all: impl Iterator<Item = (u32, u64)> + Clone) -> u32 {
    let n = all.clone().map(|(_, n)| n).sum::<u64>().max(1);
    let one = |shift: u32| {
        let sum: u64 = all
            .clone()
            .map(|(c, n)| u64::from(part(c, shift)) * n)
            .sum();
        // No more than the 255 that each is at most.
        u32::try_from((sum + n / 2) / n).unwrap_or(255) << shift
    };
    one(24) | one(16) | one(8) | one(0)
}

/// `colors` as an older palette, or as it is when it is one: of each eight the color they are on the
/// whole, by how often `used` says each is; all alike where none is.
pub(super) fn older_palette(colors: &[u32], used: &Used) -> Vec<u32> {
    if colors.len() <= OLDER {
        return colors.to_vec();
    }
    let eights = colors.chunks(usize::from(SCALE)).enumerate();
    let one = |(at, eight): (usize, &[u32])| {
        let first = at * usize::from(SCALE);
        let counts = used.0.get(first..first + eight.len()).unwrap_or(&[]);
        let all = counts.iter().all(|n| *n == 0);
        let count = |k: usize| if all { 1 } else { counts[k] };
        middle(eight.iter().enumerate().map(|(k, c)| (*c, count(k))))
    };
    eights.map(one).collect()
}

/// A picture with a palette of its own.
pub(super) struct Fitted {
    pub colors: Vec<u32>,
    /// A number of it for each pixel.
    pixels: Vec<u8>,
    /// Whether the picture had more colors than that.
    fewer: bool,
}

/// How far two colors are from each other.
fn apart(a: u32, b: u32) -> u32 {
    let one = |shift: u32| part(a, shift).abs_diff(part(b, shift)).pow(2);
    one(24) + one(16) + one(8) + one(0)
}

/// Which of `colors` is the nearest to `c`.
fn nearest(colors: &[u32], c: u32) -> usize {
    let all = colors.iter().enumerate();
    all.min_by_key(|(_, x)| apart(**x, c)).map_or(0, |(k, _)| k)
}

/// The part of the color `c` that is `shift` bits up.
fn part(c: u32, shift: u32) -> u32 {
    c >> shift & 0xFF
}

/// At most `most` colors for `all`, each color so many times: those that differ most, and are used
/// most, are set apart first.
fn split(all: Vec<(u32, u64)>, most: usize) -> Vec<u32> {
    /// Colors that are one so far, the part they differ most in, and how much it is to part them.
    struct Heap {
        of: Vec<(u32, u64)>,
        shift: u32,
        worth: u64,
    }
    let heap = |of: Vec<(u32, u64)>| {
        let wide = |shift: u32| {
            let parts = || of.iter().map(|(c, _)| part(*c, shift));
            parts().max().unwrap_or(0) - parts().min().unwrap_or(0)
        };
        let shift = [0, 8, 16, 24]
            .into_iter()
            .max_by_key(|s| wide(*s))
            .unwrap_or(0);
        let n: u64 = of.iter().map(|(_, n)| n).sum();
        let worth = u64::from(wide(shift)).pow(2) * n;
        Heap { of, shift, worth }
    };
    let mut heaps = vec![heap(all)];
    while heaps.len() < most {
        let widest = heaps.iter().enumerate().max_by_key(|(_, h)| h.worth);
        let Some((at, _)) = widest.filter(|(_, h)| h.worth > 0) else {
            break;
        };
        let Heap { of, shift, .. } = heaps.swap_remove(at);
        let between = part(middle(of.iter().copied()), shift);
        // The middle is rounded, so it may be the greatest there is.
        let most = of.iter().map(|(c, _)| part(*c, shift)).max().unwrap_or(0);
        let between = between.min(most.saturating_sub(1));
        let (low, high) = of
            .into_iter()
            .partition(|(c, _)| part(*c, shift) <= between);
        heaps.extend([heap(low), heap(high)]);
    }
    let all = heaps.iter().filter(|h| !h.of.is_empty());
    all.map(|h| middle(h.of.iter().copied())).collect()
}

/// The later picture `i`, whose palette is `palette`, in the older palette that suits it. Its first
/// color stays what the first eight were: a surface may show nothing where a picture has it. In one
/// that has nothing else they are colors as any.
pub(super) fn fitted(i: &Image, palette: &[u32]) -> Fitted {
    /// How often the colors are moved to the middle of what is nearest to each.
    const TURNS: usize = 6;
    const MOST: usize = OLDER - 1;
    let all = numbers(&i.pixels);
    let color = |n: u16| palette.get(usize::from(n)).copied().unwrap_or(0);
    let clear = all.iter().any(|n| *n >= SCALE);
    let none = |n: u16| clear && n < SCALE;
    let (mut first, mut counts) = (BTreeMap::new(), BTreeMap::new());
    for n in &all {
        let held = if none(*n) { &mut first } else { &mut counts };
        *held.entry(color(*n)).or_insert(0u64) += 1;
    }
    // In the order of their numbers, so that it is the same everywhere.
    let counts: Vec<(u32, u64)> = counts.into_iter().collect();
    let mut colors: Vec<u32> = split(counts.clone(), MOST);
    if counts.len() > MOST {
        for _ in 0..TURNS {
            let mut near: Vec<Vec<(u32, u64)>> = vec![Vec::new(); colors.len()];
            for c in &counts {
                near[nearest(&colors, c.0)].push(*c);
            }
            for (color, near) in colors.iter_mut().zip(&near) {
                if !near.is_empty() {
                    *color = middle(near.iter().copied());
                }
            }
        }
    }
    let to: BTreeMap<u32, u8> = (counts.iter())
        .map(|(c, _)| {
            (
                *c,
                u8::try_from(nearest(&colors, *c) + 1).unwrap_or(u8::MAX),
            )
        })
        .collect();
    let pixels = (all.iter())
        .map(|n| if none(*n) { 0 } else { to[&color(*n)] })
        .collect();
    let fewer = first.len() > 1 || counts.len() > MOST;
    colors.insert(0, middle(first.iter().map(|(c, n)| (*c, *n))));
    colors.resize(OLDER, 0);
    Fitted {
        colors,
        pixels,
        fewer,
    }
}

/// The picture `i` as `f` has it, as the image texture `id`, in the palette `its`.
pub(super) fn fitted_texture(
    era: EraId,
    id: DataId,
    i: &Image,
    f: &Fitted,
    its: DataId,
) -> Result<Written, AssetError> {
    let head = head(id, 0, (i.head.width, i.head.height), PFID_P8, Some(its));
    Ok(Written {
        bytes: head.encode_texture_for(era, &f.pixels)?,
        fewer: f.fewer,
    })
}

/// `colors` as a later palette, or as it is when it is one.
pub(super) fn later_palette(colors: &[u32]) -> Vec<u32> {
    if colors.len() > OLDER {
        return colors.to_vec();
    }
    let each = colors.iter().flat_map(|c| [*c; SCALE as usize]);
    each.collect()
}

fn unsupported(what: &'static str, value: u32) -> AssetError {
    AssetError::Unsupported { what, value }
}

/// The picture `i` with its colors, those of `palette` where it has none itself.
fn colors(i: &Image, palette: Option<&[u32]>) -> Result<Rgba, AssetError> {
    let (w, h) = (i.head.width, i.head.height);
    let refused = |_| unsupported("pixels of a borrowed picture", i.head.format);
    if i.head.format == PFID_CUSTOM_B8G8R8 {
        let threes = i.pixels.as_chunks::<3>().0;
        return Ok(Rgba {
            width: w,
            height: h,
            pixels: threes
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
        });
    }
    let expanded = || {
        let colors = palette.and_then(ExpandedPalette::from_dat);
        colors.ok_or_else(|| unsupported("palette of a borrowed picture", i.head.format))
    };
    let format = PixelFormatId::from_raw(i.head.format);
    let decoded = match format {
        PixelFormatId::P8 => decode_surface(
            SourcePixels::Palettised8 {
                indices: &i.pixels,
                palette: &expanded()?,
                clip_map: false,
            },
            w,
            h,
        ),
        PixelFormatId::Index16 => decode_surface(
            SourcePixels::Palettised16 {
                indices: &numbers(&i.pixels),
                palette: &expanded()?,
                clip_map: false,
            },
            w,
            h,
        ),
        PixelFormatId::Dxt1
        | PixelFormatId::Dxt2
        | PixelFormatId::Dxt3
        | PixelFormatId::Dxt4
        | PixelFormatId::Dxt5 => decode_surface(
            SourcePixels::Dxt {
                format,
                blocks: &i.pixels,
            },
            w,
            h,
        ),
        PixelFormatId::CustomRawJpeg => decode_surface(SourcePixels::Jpeg(&i.pixels), w, h),
        PixelFormatId::CustomLscapeR8G8B8 | PixelFormatId::CustomLscapeAlpha => {
            return Err(unsupported("picture of the land", i.head.format))
        }
        _ => decode_surface(
            SourcePixels::Direct {
                format,
                bits: &i.pixels,
                pitch: 0,
            },
            w,
            h,
        ),
    }
    .map_err(refused)?;
    let plain = if block_source_format(decoded.format).is_some() {
        decode_block_chain(&decoded).map_err(refused)?
    } else {
        decoded
    };
    let first = plain.levels.first().map_or(&[][..], Vec::as_slice);
    Ok(Rgba::from_bgra(plain.width, plain.height, first))
}

/// The numbers of a 16-bit palette picture.
fn numbers(pixels: &[u8]) -> Vec<u16> {
    let pairs = pixels.as_chunks::<2>().0;
    pairs.iter().map(|p| u16::from_le_bytes(*p)).collect()
}

/// A record written, and whether its picture lost some of its colors.
pub(super) struct Written {
    pub bytes: Vec<u8>,
    pub fewer: bool,
}

/// The picture `i` as the image record `id` of files of `era` from before Throne of Destiny: three
/// bytes a pixel, black where nothing is drawn.
pub(super) fn older_picture(
    era: EraId,
    id: DataId,
    i: &Image,
    palette: Option<&[u32]>,
) -> Result<Written, AssetError> {
    let p = colors(i, palette)?;
    let quads = p.pixels.as_chunks::<4>().0;
    let fewer = quads.iter().any(|q| !matches!(q[3], 0 | 255));
    let px: Vec<u8> = quads
        .iter()
        .flat_map(|q| {
            if q[3] == 0 {
                [0; 3]
            } else {
                [q[0], q[1], q[2]]
            }
        })
        .collect();
    let head = head(id, 0, (p.width, p.height), PFID_CUSTOM_B8G8R8, None);
    let bytes = head.encode_for(era, &px)?;
    Ok(Written { bytes, fewer })
}

/// An older image as the image record `id` of the later files.
pub(super) fn later_picture(id: DataId, i: &Image) -> Result<Vec<u8>, AssetError> {
    let p = colors(i, None)?;
    let quads = p.pixels.as_chunks::<4>().0;
    let (format, px): (u32, Vec<u8>) = if (p.width, p.height) == (ICON, ICON) {
        let px = quads.iter().flat_map(|q| match q {
            [0, 0, 0, _] => [255, 255, 255, 0],
            [r, g, b, _] => [*b, *g, *r, 255],
        });
        (PFID_A8R8G8B8, px.collect())
    } else {
        let px = quads.iter().flat_map(|q| [q[2], q[1], q[0]]);
        (PFID_R8G8B8, px.collect())
    };
    Ok(head(id, INTERFACE, (p.width, p.height), format, None).encode(&px))
}

/// The picture `i` as the image texture `id` of files of `era` from before Throne of Destiny, which
/// holds its pixels: numbers of the palette `its` where it has such, else 16 bits a pixel.
pub(super) fn older_texture(
    era: EraId,
    id: DataId,
    i: &Image,
    palette: Option<&[u32]>,
    its: Option<DataId>,
) -> Result<Written, AssetError> {
    let size = (i.head.width, i.head.height);
    let indexed = |px: &[u8]| head(id, 0, size, PFID_P8, its).encode_texture_for(era, px);
    match i.head.format {
        PFID_P8 => Ok(Written {
            bytes: indexed(&i.pixels)?,
            fewer: false,
        }),
        PFID_INDEX16 => {
            let all = numbers(&i.pixels);
            let px: Vec<u8> = (all.iter())
                .map(|n| u8::try_from(n / SCALE).unwrap_or(u8::MAX))
                .collect();
            Ok(Written {
                bytes: indexed(&px)?,
                fewer: all.iter().any(|n| n % SCALE != 0),
            })
        }
        _ => Ok(Written {
            bytes: texture_holding(era, id, &colors(i, palette)?)?,
            fewer: true,
        }),
    }
}

/// An older texture as the later files have one: the texture `id`, and the picture `picture` it
/// names, whose palette is `its`.
pub(super) fn later_texture(
    (id, picture): (DataId, DataId),
    i: &Image,
    its: Option<DataId>,
) -> Result<[(DataId, Vec<u8>); 2], AssetError> {
    let size = (i.head.width, i.head.height);
    let bytes = match PixelFormatId::from_raw(i.head.format) {
        PixelFormatId::P8 => {
            let wide = |n: &u8| (u16::from(*n) * SCALE).to_le_bytes();
            let px: Vec<u8> = i.pixels.iter().flat_map(wide).collect();
            head(picture, BODY, size, PFID_INDEX16, its).encode(&px)
        }
        PixelFormatId::R5G6B5 => {
            let p = colors(i, None)?;
            let quads = p.pixels.as_chunks::<4>().0.iter();
            let px: Vec<u8> = quads.flat_map(|q| [q[2], q[1], q[0]]).collect();
            head(picture, BODY, size, PFID_R8G8B8, None).encode(&px)
        }
        PixelFormatId::A4R4G4B4 | PixelFormatId::A1R5G5B5 => {
            let p = colors(i, None)?;
            let quads = p.pixels.as_chunks::<4>().0.iter();
            let px: Vec<u8> = quads.flat_map(|q| [q[2], q[1], q[0], q[3]]).collect();
            head(picture, BODY, size, PFID_A8R8G8B8, None).encode(&px)
        }
        _ => return Err(unsupported("picture of the land", i.head.format)),
    };
    let texture = SurfaceTexture {
        id,
        data_category: 0,
        // The constant every image texture carries.
        unknown_byte: 2,
        source_levels: vec![picture],
    };
    Ok([(id, texture.encode()), (picture, bytes)])
}

fn head(
    id: DataId,
    data_category: u32,
    (width, height): (u32, u32),
    format: u32,
    default_palette_id: Option<DataId>,
) -> RenderSurface {
    RenderSurface {
        id,
        data_category,
        width,
        height,
        format,
        image_size: 0,
        data_offset: 0,
        default_palette_id,
    }
}
