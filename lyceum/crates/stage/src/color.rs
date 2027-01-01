//! The one color a surface is drawn in: the average of its picture, each point counted by how
//! solid it is, or the plain color of a surface with no picture. A picture with holes (leaves, a
//! grate, a banner's fringe) also has a mask, which keeps its outline.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use dereth_assets::{Palette, RenderSurface, Surface, SurfaceTexture};
use dereth_dat::{divine_type, ContainerEra, DbType};
use dereth_primitives::num::math;
use dereth_primitives::{DataId, TextureData, TextureFormat};
use dereth_render_cpu::palette::ExpandedPalette;
use dereth_render_cpu::pixel_format::PixelFormatId;
use dereth_render_cpu::{decode_surface, dxt, SourcePixels};

use crate::files::{held, portal, Changed, Files, Noted};

/// Red, green, blue as the files store them, and how solid it is: 255 hides what is behind.
pub type Color = [u8; 4];

/// The bits of a surface's type that say it has a picture.
const PICTURED: u32 = 6;
/// The bit that says black (or the picture's own key) is a hole.
const HOLED: u32 = 4;
/// What a surface nothing can be read of is drawn as.
const UNKNOWN: Coat = Coat {
    color: [128, 128, 128, 255],
    pictured: true,
    mask: None,
};

/// A mask's side, in points, and how many sizes of it there are, each half the one before.
const SIDE: usize = 64;
const SIZES: usize = 5;

/// Where a picture is solid: a small copy of its outline, and smaller ones for a view from afar.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Pod, Zeroable)]
pub struct Mask {
    /// The points of each size in turn, in rows from the top, eight to a word with the leftmost
    /// lowest, each 0 to 15.
    points: [u32; 682],
}

/// What a surface is drawn as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coat {
    pub color: Color,
    /// Whether it has a picture, and isn't one plain color.
    pub pictured: bool,
    /// Where it is, when its picture has holes; its color then says how solid it is there.
    pub mask: Option<Arc<Mask>>,
}

/// The surfaces and pictures read so far.
#[derive(Debug, Default)]
pub struct Colors {
    read: Mutex<HashMap<DataId, Coat>>,
    /// Every record that was asked for to read them.
    from: Mutex<HashSet<DataId>>,
}

impl Colors {
    /// The same for files that have only `changed` otherwise: nothing when that is part of any.
    pub(crate) fn after(&self, changed: &Changed) -> Option<Self> {
        let from = held(&self.from);
        if changed.portal.iter().any(|id| from.contains(id)) {
            return None;
        }
        Some(Self {
            read: Mutex::new(held(&self.read).clone()),
            from: Mutex::new(from.clone()),
        })
    }

    /// `files`, to read something from that is a color too.
    pub(crate) fn noted<'a>(&'a self, files: &'a dyn Files) -> Noted<'a> {
        Noted::new(files, &self.from)
    }

    /// What the surface `id` is drawn as.
    pub fn surface(&self, files: &dyn Files, id: DataId) -> Coat {
        self.kept(files, id, |files| {
            let s: Surface = portal(files, id)?;
            let mut coat = if s.surface_type & PICTURED != 0 {
                picture(files, s.orig_texture_id?, s.surface_type & HOLED != 0)?
            } else {
                let [b, g, r, _] = s.color_value?.to_le_bytes();
                Coat {
                    color: [r, g, b, 255],
                    pictured: false,
                    mask: None,
                }
            };
            coat.color = lifted(coat.color);
            let solid = f32::from(coat.color[3]) * (1.0 - s.translucency.clamp(0.0, 1.0));
            // LINT-OK: a share of a byte.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let solid = solid.round() as u8;
            coat.color[3] = solid;
            Some(coat)
        })
    }

    /// The color of the picture `id`.
    pub fn picture(&self, files: &dyn Files, id: DataId) -> Color {
        lifted(
            self.kept(files, id, |files| picture(files, id, false))
                .color,
        )
    }

    /// The color of ground drawn with the picture `id`. Ground is solid, whatever the picture says of
    /// how solid it is: some keep something else there.
    pub fn ground(&self, files: &dyn Files, id: DataId) -> Color {
        let color = self.picture(files, id);
        if color[3] == 255 {
            return color;
        }
        let points = pixels_of(files, id).and_then(|(id, header, bytes)| {
            let mut points = bgra(files, id, &header, header.payload(&bytes)?, false)?;
            points
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p[3] = 255);
            average(&points)
        });
        points.map_or(color, lifted)
    }

    fn kept(
        &self,
        files: &dyn Files,
        id: DataId,
        make: impl FnOnce(&dyn Files) -> Option<Coat>,
    ) -> Coat {
        if let Some(coat) = held(&self.read).get(&id) {
            return coat.clone();
        }
        // Read with the lock let go: two threads may both read it, and both read the same.
        let coat = make(&self.noted(files)).unwrap_or(UNKNOWN);
        held(&self.read).insert(id, coat.clone());
        coat
    }
}

/// `color` as it is drawn: an average looks darker than the picture it is of, whose light places
/// the eye goes by, so it is made a little brighter, dark ones the most.
pub fn lifted([r, g, b, a]: Color) -> Color {
    // LINT-OK: a byte's range stays one.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lift = |c: u8| (math::powf(f32::from(c) / 255.0, 0.78) * 255.0).round() as u8;
    [lift(r), lift(g), lift(b), a]
}

/// The picture `id` as `files` have it: its points in rows from the top, each blue, green, red and
/// how solid it is. Of one that has two sizes it is the smaller. Nothing for a record that is no
/// picture, and for one that isn't there or doesn't read.
#[must_use]
pub fn read_picture(files: &dyn Files, id: DataId) -> Option<TextureData> {
    let (id, header, bytes) = pixels_of(files, id)?;
    let points = bgra(files, id, &header, header.payload(&bytes)?, false)?;
    let (width, height) = (header.width, header.height);
    let whole = width as usize * height as usize * 4;
    (whole > 0 && points.len() >= whole).then(|| TextureData {
        width,
        height,
        format: TextureFormat::Bgra8,
        levels: vec![points],
    })
}

/// What the picture `id` alone is drawn as.
fn picture(files: &dyn Files, id: DataId, holed: bool) -> Option<Coat> {
    let (id, header, bytes) = pixels_of(files, id)?;
    let payload = header.payload(&bytes)?;
    let points = bgra(files, id, &header, payload, holed)?;
    let mut color = average(&points)?;
    let mask = mask(&points, header.width as usize).map(Arc::new);
    if mask.is_some() {
        color[3] = 255;
    }
    Some(Coat {
        color,
        pictured: true,
        mask,
    })
}

/// The mask of a picture `width` points wide, given as blue, green, red and solidity: nothing
/// when it has no holes, or is little else.
fn mask(bgra: &[u8], width: usize) -> Option<Mask> {
    let points = bgra.as_chunks::<4>().0;
    let height = points.len().checked_div(width)?;
    let open = points.iter().filter(|p| p[3] < 128).count();
    if open * 50 < points.len() || open * 50 > points.len() * 49 {
        return None;
    }
    let mut out = Mask::zeroed();
    let mut first = 0;
    for side in (0..SIZES).map(|i| SIDE >> i) {
        // The points of the picture a point of the mask covers, one way.
        let span = |i: usize, all: usize| {
            let first = i * all / side;
            first..((i + 1) * all / side).max(first + 1)
        };
        for y in 0..side {
            for x in 0..side {
                let (mut sum, mut n) = (0, 0);
                for v in span(y, height) {
                    for u in span(x, width) {
                        sum += u32::from(points[v * width + u][3]);
                        n += 1;
                    }
                }
                let at = y * side + x;
                out.points[first + at / 8] |= (sum / n / 17) << (4 * (at % 8));
            }
        }
        first += side * side / 8;
    }
    Some(out)
}

/// The record that holds the pixels of the picture `id`: the smaller of its two sizes when it
/// has two.
fn pixels_of(files: &dyn Files, id: DataId) -> Option<(DataId, RenderSurface, Vec<u8>)> {
    match divine_type(id)? {
        // Before Throne of Destiny a picture carries its own pixels.
        DbType::SurfaceTexture if files.era(id) == ContainerEra::Classic => {
            let bytes = files.portal(id)?;
            let header = RenderSurface::from_classic_texture(id, &bytes).ok()?;
            Some((id, header, bytes))
        }
        DbType::SurfaceTexture => {
            let t: SurfaceTexture = portal(files, id)?;
            pixels_of(files, *t.source_levels.last()?)
        }
        DbType::RenderSurface => {
            let bytes = files.portal(id)?;
            let header = portal(files, id)?;
            Some((id, header, bytes))
        }
        _ => None,
    }
}

/// A picture's points, blue, green, red and how solid each is.
fn bgra(
    files: &dyn Files,
    id: DataId,
    header: &RenderSurface,
    payload: &[u8],
    clip_map: bool,
) -> Option<Vec<u8>> {
    use PixelFormatId as P;
    let (w, h) = (header.width, header.height);
    let classic = files.era(id) == ContainerEra::Classic;
    let format = P::from_raw(header.format);
    let palette = || {
        let p: Palette = portal(files, header.default_palette_id?)?;
        ExpandedPalette::from_dat(&p.colors_argb)
    };
    let decoded = |src: SourcePixels<'_>| {
        let d = decode_surface(src, w, h).ok()?;
        (d.format == TextureFormat::Bgra8)
            .then(|| d.levels.into_iter().next())
            .flatten()
    };
    let wide = |indices: &[u16]| {
        decoded(SourcePixels::Palettised16 {
            indices,
            palette: &palette()?,
            clip_map,
        })
    };
    match format {
        P::Dxt1 | P::Dxt2 | P::Dxt3 | P::Dxt4 | P::Dxt5 => dxt::decode(format, payload, w, h).ok(),
        P::Index16 => wide(
            &payload
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect::<Vec<_>>(),
        ),
        // The older files' palettes have 256 colors, which the longer table holds eight apart.
        P::P8 if classic => wide(
            &payload
                .iter()
                .map(|&i| u16::from(i) << 3)
                .collect::<Vec<_>>(),
        ),
        P::P8 => decoded(SourcePixels::Palettised8 {
            indices: payload,
            palette: &palette()?,
            clip_map,
        }),
        // The older files hold a land picture as three planes: red, green, then blue.
        P::CustomLscapeR8G8B8 if classic => {
            let n = w as usize * h as usize;
            let (r, rest) = payload.split_at_checked(n)?;
            let (g, rest) = rest.split_at_checked(n)?;
            let b = rest.get(..n)?;
            let bgr: Vec<u8> = (0..n).flat_map(|i| [b[i], g[i], r[i]]).collect();
            decoded(SourcePixels::LandscapeRgb(&bgr))
        }
        // The later ones hold it point by point, in the same order of colors.
        P::CustomLscapeR8G8B8 => {
            let points = payload.as_chunks::<3>().0;
            let bgr: Vec<u8> = points.iter().flat_map(|&[r, g, b]| [b, g, r]).collect();
            decoded(SourcePixels::LandscapeRgb(&bgr))
        }
        P::CustomLscapeAlpha => decoded(SourcePixels::LandscapeAlpha(payload)),
        P::CustomRawJpeg => decoded(SourcePixels::Jpeg(payload)),
        other => decoded(SourcePixels::Direct {
            format: other,
            bits: payload,
            pitch: 0,
        }),
    }
}

/// The average of points given as blue, green, red and solidity, each counted by its solidity.
pub fn average(bgra: &[u8]) -> Option<Color> {
    let points = bgra.as_chunks::<4>().0;
    if points.is_empty() {
        return None;
    }
    let mut sum = [0u64; 4];
    for p in points {
        let a = u64::from(p[3]);
        for (s, c) in sum.iter_mut().zip([p[2], p[1], p[0]]) {
            *s += u64::from(c) * a;
        }
        sum[3] += a;
    }
    let solid = sum[3].max(1);
    let n = points.len() as u64;
    // LINT-OK: averages of bytes.
    #[allow(clippy::cast_possible_truncation)]
    let part = |s: u64, n: u64| ((s + n / 2) / n) as u8;
    Some([
        part(sum[0], solid),
        part(sum[1], solid),
        part(sum[2], solid),
        part(sum[3], n),
    ])
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;

    /// A picture `side` points wide and high, of the solidity `at` says for each column and row.
    fn picture(side: usize, at: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        (0..side * side)
            .flat_map(|i| [10, 20, 30, at(i % side, i / side)])
            .collect()
    }

    /// The point `(x, y)` of the size of `mask` that is `side` points wide.
    fn point(mask: &Mask, side: usize, x: usize, y: usize) -> u32 {
        let first: usize = (0..SIZES)
            .map(|i| SIDE >> i)
            .take_while(|s| *s > side)
            .map(|s| s * s / 8)
            .sum();
        let at = y * side + x;
        mask.points[first + at / 8] >> (4 * (at % 8)) & 15
    }

    #[test]
    fn an_average_counts_each_point_by_how_solid_it_is() {
        // Blue, green, red: a solid red point, and a blue one that isn't there.
        let points = [0, 0, 200, 255, 255, 0, 0, 0];
        assert_eq!(average(&points), Some([200, 0, 0, 128]));
        assert_eq!(average(&[]), None);
    }

    /// Data files of one layout, without a record.
    struct Bare(ContainerEra);

    impl Files for Bare {
        fn portal(&self, _: DataId) -> Option<Vec<u8>> {
            None
        }

        fn cell(&self, _: DataId) -> Option<Vec<u8>> {
            None
        }

        fn era(&self, _: DataId) -> ContainerEra {
            self.0
        }

        fn cell_era(&self) -> ContainerEra {
            self.0
        }
    }

    #[test]
    fn the_picture_of_a_ground_is_red_green_blue_in_the_older_files_and_the_later_ones() {
        // Two points of water: a little red, more green, most blue.
        let whole = [[26, 41, 61], [28, 43, 63]];
        let points = whole.concat();
        let planes = [26, 28, 41, 43, 61, 63];
        let id = DataId(0x0600_0001);
        for (era, payload) in [
            (ContainerEra::Classic, &planes[..]),
            (ContainerEra::Modern, &points[..]),
        ] {
            let header = RenderSurface {
                id,
                data_category: 0,
                width: 2,
                height: 1,
                format: 243,
                image_size: 6,
                data_offset: 0,
                default_palette_id: None,
            };
            let read = bgra(&Bare(era), id, &header, payload, false).expect("a picture");
            assert_eq!(average(&read), Some([27, 42, 62, 255]), "{era:?}");
        }
    }

    #[test]
    fn a_mask_has_the_holes_of_its_picture_at_every_size() {
        // The upper right quarter is solid.
        for side in [16, 100, 256] {
            let solid = |x, y| {
                if x >= side / 2 && y < side / 2 {
                    255
                } else {
                    0
                }
            };
            let mask = mask(&picture(side, solid), side).expect("holes");
            for size in (0..SIZES).map(|i| SIDE >> i) {
                for (x, y) in (0..size).flat_map(|x| (0..size).map(move |y| (x, y))) {
                    let there = x >= size / 2 && y < size / 2;
                    let is = point(&mask, size, x, y);
                    assert_eq!(is, if there { 15 } else { 0 }, "{side} {size} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn only_a_picture_with_holes_and_something_between_them_has_a_mask() {
        assert_eq!(mask(&picture(32, |_, _| 255), 32), None);
        assert_eq!(mask(&picture(32, |_, _| 0), 32), None);
        // One point in a thousand is no hole.
        assert_eq!(
            mask(&picture(32, |x, y| if x + y == 0 { 0 } else { 255 }), 32),
            None
        );
    }

    #[test]
    fn a_color_is_lifted_without_changing_black_white_or_how_solid_it_is() {
        assert_eq!(lifted([0, 255, 0, 77]), [0, 255, 0, 77]);
        for c in 1..255 {
            let [r, ..] = lifted([c, 0, 0, 255]);
            assert!(r > c || (r == c && c > 240), "{c} becomes {r}");
        }
    }
}
