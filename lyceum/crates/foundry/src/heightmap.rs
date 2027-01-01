//! Heightmaps: the land of a range of landblocks as two images an outside tool can paint, and the
//! same images read back as edits of the land.
//!
//! An image has a pixel for every vertex of the world's land grid over the range, the vertices on
//! the range's edges included, so a range of `n` landblocks east to west on a 24-meter grid is
//! `8n + 1` pixels wide. Its top row is the range's north edge and its left column its west edge.
//!
//! - The heights image is 8-bit grayscale: each pixel is the vertex's height as an entry of the
//!   region's height table (0 to 255), not meters. A finer grid's fine heights are not in it;
//!   a vertex an import leaves as it was keeps its own.
//! - The terrain image is 8-bit indexed: each pixel is the vertex's terrain type (0 to 31). A
//!   vertex whose type an import leaves as it was keeps its variant; one given a new type takes
//!   the type alone.
//!
//! An import writes only the vertices the images change, as ordinary vertex rows, in one step.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::compile::Field;
use crate::edit::{Applied, Op, Session, VertexSet};
use crate::error::Error;

/// The highest terrain type.
const TYPES: u8 = 31;

/// The folder beside a world's `world.toml` its heightmaps are kept in.
pub const FOLDER: &str = "heightmaps";

/// The two images of `range` in folder `dir`: the heights and the terrain types.
#[must_use]
pub fn files(dir: &Path, range: Range) -> (PathBuf, PathBuf) {
    let name = range.name();
    (
        dir.join(format!("{name}.heights.png")),
        dir.join(format!("{name}.terrain.png")),
    )
}

/// A rectangle of landblocks, its corners inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    /// The south-west landblock's x and y.
    pub west: u8,
    pub south: u8,
    /// The north-east landblock's x and y.
    pub east: u8,
    pub north: u8,
}

impl Range {
    /// The landblocks between `a` and `b`, any two opposite corners.
    #[must_use]
    pub fn new(a: u16, b: u16) -> Self {
        let [ax, ay] = a.to_be_bytes();
        let [bx, by] = b.to_be_bytes();
        Self {
            west: ax.min(bx),
            south: ay.min(by),
            east: ax.max(bx),
            north: ay.max(by),
        }
    }

    /// The range as its corners name it: `A9B4` for one landblock, `A9B4-AAB5` for more.
    #[must_use]
    pub fn name(&self) -> String {
        let sw = u16::from_be_bytes([self.west, self.south]);
        let ne = u16::from_be_bytes([self.east, self.north]);
        if sw == ne {
            format!("{sw:04X}")
        } else {
            format!("{sw:04X}-{ne:04X}")
        }
    }

    /// The images' width and height in pixels, with `steps` grid steps a landblock.
    #[must_use]
    pub fn size(&self, steps: u32) -> (u32, u32) {
        (
            u32::from(self.east - self.west + 1) * steps + 1,
            u32::from(self.north - self.south + 1) * steps + 1,
        )
    }

    /// The grid point under pixel `(px, py)`.
    fn point(&self, steps: u32, px: u32, py: u32) -> (u32, u32) {
        let (_, h) = self.size(steps);
        (
            u32::from(self.west) * steps + px,
            u32::from(self.south) * steps + (h - 1 - py),
        )
    }
}

/// The land of a range as two images' pixels, row by row from the north-west corner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heightmap {
    pub width: u32,
    pub height: u32,
    /// Each vertex's height-table entry; 0 where the world has no landblock.
    pub heights: Vec<u8>,
    /// Each vertex's terrain type; 0 where the world has no landblock.
    pub terrain: Vec<u8>,
}

impl Heightmap {
    /// The land of `range` as `session` holds it.
    #[must_use]
    pub fn export(session: &Session, range: Range) -> Self {
        let steps = crate::land::world_grid(session.grid()).steps_per_block();
        let (width, height) = range.size(steps);
        let mut heights = Vec::with_capacity((width * height) as usize);
        let mut terrain = Vec::with_capacity(heights.capacity());
        for py in 0..height {
            for px in 0..width {
                let (gx, gy) = range.point(steps, px, py);
                let v = session.vertex(gx, gy);
                heights.push(v.as_ref().map_or(0, |v| v.height));
                terrain.push(v.map_or(0, |v| {
                    u8::try_from(crate::land::ground_type(v.terrain)).unwrap_or(0)
                }));
            }
        }
        Self {
            width,
            height,
            heights,
            terrain,
        }
    }

    /// The heights image, as PNG bytes.
    ///
    /// # Errors
    /// When the image cannot be encoded.
    pub fn heights_png(&self) -> Result<Vec<u8>, String> {
        encode(self.width, self.height, &self.heights, None)
    }

    /// The terrain image, as PNG bytes, each type drawn in `colors` (a gray ramp past its end).
    ///
    /// # Errors
    /// When the image cannot be encoded.
    pub fn terrain_png(&self, colors: &[[u8; 3]]) -> Result<Vec<u8>, String> {
        let palette = (0..=TYPES)
            .flat_map(|i| colors.get(usize::from(i)).copied().unwrap_or([i * 8; 3]))
            .collect();
        encode(self.width, self.height, &self.terrain, Some(palette))
    }
}

fn encode(
    width: u32,
    height: u32,
    data: &[u8],
    palette: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width, height);
    e.set_depth(png::BitDepth::Eight);
    match palette {
        Some(p) => {
            e.set_color(png::ColorType::Indexed);
            e.set_palette(p);
        }
        None => e.set_color(png::ColorType::Grayscale),
    }
    let mut w = e.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(data).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// Which image a decode is of: what it may be and what it says when it is not.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Heights,
    Terrain,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Heights => "the heights image",
            Self::Terrain => "the terrain image",
        }
    }
}

/// The pixel values of PNG `bytes`, row by row, which must be `width` by `height`.
///
/// A heights image is 8-bit grayscale; one saved as color is taken when every pixel is a gray.
/// A terrain image is indexed or grayscale, at any depth up to 8 bits, its values terrain types.
fn decode(bytes: &[u8], kind: Kind, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let what = kind.name();
    let mut d = png::Decoder::new(bytes);
    d.set_transformations(png::Transformations::IDENTITY);
    let mut reader = d.read_info().map_err(|e| format!("{what}: {e}"))?;
    // Before there is room made for it: a small file can say any size.
    let (w, h) = (reader.info().width, reader.info().height);
    if (w, h) != (width, height) {
        return Err(format!(
            "{what} is {w} by {h} pixels; the range's is {width} by {height}"
        ));
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("{what}: {e}"))?;
    let depth = frame.bit_depth as u8;
    let channels = match (frame.color_type, kind) {
        (png::ColorType::Grayscale, _) => 1,
        (png::ColorType::GrayscaleAlpha, _) => 2,
        (png::ColorType::Rgb, Kind::Heights) => 3,
        (png::ColorType::Rgba, Kind::Heights) => 4,
        (png::ColorType::Indexed, Kind::Terrain) => 1,
        (c, Kind::Heights) => return Err(format!("{what} is {c:?}; it must be grayscale")),
        (c, Kind::Terrain) => {
            return Err(format!("{what} is {c:?}; it must be indexed or grayscale"))
        }
    };
    let ok_depth = match kind {
        Kind::Heights => depth == 8,
        Kind::Terrain => channels == 1 && depth <= 8 || depth == 8,
    };
    if !ok_depth {
        return Err(format!(
            "{what} has {depth}-bit pixels; it must have 8-bit ones"
        ));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for y in 0..height as usize {
        let row = &buf[y * frame.line_size..(y + 1) * frame.line_size];
        for x in 0..width as usize {
            let v = if depth < 8 {
                let d = usize::from(depth);
                let bit = x * d;
                (row[bit / 8] >> (8 - d - bit % 8)) & ((1 << d) - 1)
            } else {
                let px = &row[x * channels..(x + 1) * channels];
                if channels >= 3 && (px[0] != px[1] || px[0] != px[2]) {
                    return Err(format!(
                        "{what} has a color at ({x}, {y}); it must be grayscale"
                    ));
                }
                px[0]
            };
            if kind == Kind::Terrain && v > TYPES {
                return Err(format!(
                    "{what} has {v} at ({x}, {y}); terrain types are 0 to {TYPES}"
                ));
            }
            out.push(v);
        }
    }
    Ok(out)
}

impl Session {
    /// The land of `range` set from PNG images: `heights` as height-table entries and, when
    /// given, `terrain` as terrain types ([`crate::heightmap`]). Only the vertices whose height or
    /// type the images change are written, in one step; none makes no step. Vertices a landblock
    /// the world lacks shares are left out. With `follow`, the target pack's outdoor statics and
    /// spawns follow the ground in the same step ([`Self::apply_following`]); and how many moved.
    ///
    /// # Errors
    /// When an image is not one this reads, or not the range's size; nothing changes then. Or as
    /// [`Self::apply`].
    pub fn import_heightmap(
        &mut self,
        range: Range,
        heights: &[u8],
        terrain: Option<&[u8]>,
        follow: bool,
    ) -> Result<(Applied, usize), Error> {
        let steps = crate::land::world_grid(self.grid()).steps_per_block();
        let (width, height) = range.size(steps);
        let heights = decode(heights, Kind::Heights, width, height).map_err(Error::Refused)?;
        let terrain = terrain
            .map(|t| decode(t, Kind::Terrain, width, height))
            .transpose()
            .map_err(Error::Refused)?;
        let mut sets = Vec::new();
        let mut held = HashMap::new();
        for py in 0..height {
            for px in 0..width {
                let i = (py * width + px) as usize;
                let (gx, gy) = range.point(steps, px, py);
                let Some(v) = self.vertex(gx, gy) else {
                    continue;
                };
                if !crate::brush::writable(self, &mut held, gx, gy) {
                    continue;
                }
                if heights[i] != v.height {
                    sets.push(VertexSet {
                        gx,
                        gy,
                        field: Field::Height,
                        value: u16::from(heights[i]),
                    });
                }
                if let Some(t) = &terrain {
                    if u16::from(t[i]) != crate::land::ground_type(v.terrain) {
                        sets.push(VertexSet {
                            gx,
                            gy,
                            field: Field::Terrain,
                            value: u16::from(t[i]),
                        });
                    }
                }
            }
        }
        if sets.is_empty() {
            return Ok((Applied::default(), 0));
        }
        let op = Op::SetVertices(sets);
        let name = range.name();
        if follow {
            self.following(&op, |s| s.apply_as(&op, "heightmap", &name))
        } else {
            self.apply_as(&op, "heightmap", &name).map(|a| (a, 0))
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's heightmap images)
    use super::*;

    #[test]
    fn an_image_that_says_it_is_huge_is_refused_by_its_size() {
        let mut huge = Vec::new();
        let e = png::Encoder::new(&mut huge, 100_000, 100_000);
        let mut w = e.write_header().unwrap();
        w.write_chunk(png::chunk::IDAT, &[]).unwrap();
        drop(w);
        let why = decode(&huge, Kind::Heights, 9, 9).unwrap_err();
        assert!(why.contains("is 100000 by 100000 pixels"), "{why}");
    }
}
