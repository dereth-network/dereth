//! The map pages' picture of a world whose land is its own: the game's own picture's parchment
//! frame kept, the world's land laid into its marker box so that a map note or the player's marker
//! lands on the land it names. The map window and the creation screen's town page show it; the
//! land converter draws it for the land it builds, and a world builder's publish draws it again
//! from the world's land as edited, so every map of the world agrees.
//!
//! The window places a marker at map coordinates `(ew, ns)` (tenths of a coordinate unit biased by
//! 1024: `b = c * 10 + 1024`) at `x0 + trunc(b_ew * w / 2048)` across and
//! `y0 + trunc((2047 - b_ns) * h / 2048)` down, `w` and `h` the box's sides. A player in global
//! land cell `l` (24 m cells from the world's south-west corner) is shown at coordinate
//! `(l - 1024) / 10 + 0.5`, so `b = l + 5`; a point a fraction into its cell sits on average at
//! `b = cells + 4.5`.

use dereth_assets::{Decode as _, RenderSurface};

use super::{MapGrid, OVERVIEW, SIDE, VERTS};

/// The map picture's marker box in its own pixels, inclusive: what the window's note binding
/// says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkerBox {
    pub x0: usize,
    pub x1: usize,
    pub y0: usize,
    pub y1: usize,
}

/// The shipped window's box.
pub const SHIPPED: MarkerBox = MarkerBox {
    x0: 6,
    x1: 247,
    y0: 8,
    y1: 258,
};

/// Where a cell's biased map value sits relative to the cell's own continuous coordinate.
const BIAS_FROM_CELLS: f64 = 4.5;

/// The picture's pixel format: three bytes a pixel, blue, green, red.
const PFID_R8G8B8: u32 = 20;

impl MarkerBox {
    fn w(&self) -> f64 {
        (self.x1 - self.x0 + 1) as f64
    }
    fn h(&self) -> f64 {
        (self.y1 - self.y0 + 1) as f64
    }

    /// The land a box pixel shows, as continuous global land-cell coordinates east and north:
    /// the span `[lo, hi)` its markers come from, each way.
    #[must_use]
    pub fn cells_of(&self, px: usize, py: usize) -> ((f64, f64), (f64, f64)) {
        let (dx, dy) = ((px - self.x0) as f64, (py - self.y0) as f64);
        let ew = (dx * 2048.0 / self.w(), (dx + 1.0) * 2048.0 / self.w());
        // Down the box is north to south: the row's top edge is its northern one.
        let ns = (
            2047.0 - (dy + 1.0) * 2048.0 / self.h(),
            2047.0 - dy * 2048.0 / self.h(),
        );
        (
            (ew.0 - BIAS_FROM_CELLS, ew.1 - BIAS_FROM_CELLS),
            (ns.0 - BIAS_FROM_CELLS, ns.1 - BIAS_FROM_CELLS),
        )
    }

    /// Whether picture pixel `(px, py)` is in the box.
    #[must_use]
    pub fn holds(&self, px: usize, py: usize) -> bool {
        (self.x0..=self.x1).contains(&px) && (self.y0..=self.y1).contains(&py)
    }

    /// The box on the picture made `k` times as large each way: each pixel `k` by `k`.
    #[must_use]
    pub const fn scaled(self, k: usize) -> Self {
        Self {
            x0: self.x0 * k,
            x1: (self.x1 + 1) * k - 1,
            y0: self.y0 * k,
            y1: (self.y1 + 1) * k - 1,
        }
    }
}

/// How many times as large each way the map picture is made: [`INTERFACE_SCALE`] times as large
/// as the map pages show it, where they stretch the part of the world the land takes (`side` of
/// the world's `whole`, one way) over the whole marker box. At least [`INTERFACE_SCALE`], and at
/// most [`MOST_ENLARGED`].
#[must_use]
pub fn enlargement(side: f64, whole: f64) -> usize {
    let shown = if side <= 0.0 {
        1
    } else {
        // LINT-OK: a small whole number, held to the range below.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = (whole / side).ceil() as usize;
        k.clamp(1, MOST_ENLARGED)
    };
    (shown * INTERFACE_SCALE).min(MOST_ENLARGED)
}

/// How many times as large again as the pages show it the map picture is made, so it keeps its
/// own texels on an interface drawn up to this many times as large.
pub const INTERFACE_SCALE: usize = 2;

/// The most the map picture is enlarged: a picture past this is larger than any page shows.
pub const MOST_ENLARGED: usize = 8;

/// `rgb`, `w` by `h`, made `k` times as large each way, each pixel blended from the four about
/// its middle.
#[must_use]
pub fn enlarge(rgb: &[u8], (w, h): (usize, usize), k: usize) -> Vec<u8> {
    let (bw, bh) = (w * k, h * k);
    let mut out = vec![0u8; bw * bh * 3];
    let at = |x: usize, y: usize, c: usize| f64::from(rgb[(y * w + x) * 3 + c]);
    for y in 0..bh {
        // LINT-OK: pixels of a picture of a few hundred a side.
        #[allow(clippy::cast_precision_loss)]
        let v = ((y as f64 + 0.5) / k as f64 - 0.5).clamp(0.0, (h - 1) as f64);
        // LINT-OK: inside the picture, as clamped above.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let y0 = v.floor() as usize;
        let (y1, fy) = ((y0 + 1).min(h - 1), v - v.floor());
        for x in 0..bw {
            #[allow(clippy::cast_precision_loss)]
            let u = ((x as f64 + 0.5) / k as f64 - 0.5).clamp(0.0, (w - 1) as f64);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let x0 = u.floor() as usize;
            let (x1, fx) = ((x0 + 1).min(w - 1), u - u.floor());
            for c in 0..3 {
                let top = at(x0, y0, c) * (1.0 - fx) + at(x1, y0, c) * fx;
                let bottom = at(x0, y1, c) * (1.0 - fx) + at(x1, y1, c) * fx;
                // LINT-OK: a blend of bytes.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let v = (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
                out[(y * bw + x) * 3 + c] = v;
            }
        }
    }
    out
}

/// The overview's pixel (continuous, pixel centers at whole numbers) showing global land-cell
/// coordinates `(u, v)` east and north: the overview is the world picture of `3` pixels a land
/// cell and `vertices * 3` a side, its pixel `i` at cell `(i - 1) / 3` east and its row `j` at
/// cell `last - (j - 1) / 3` north, shrunk to `side` pixels.
#[must_use]
pub fn overview_at(u: f64, v: f64, vertices: usize, side: usize) -> (f64, f64) {
    let picture = (vertices * 3) as f64;
    let last = (vertices - 1) as f64;
    let scale = side as f64 / picture;
    let i = 3.0 * u + 1.0;
    let j = 3.0 * (last - v) + 1.0;
    ((i + 0.5) * scale - 0.5, (j + 0.5) * scale - 0.5)
}

/// The map picture: `retail` (RGB, `w` x `h`) with every box pixel replaced by the mean of the
/// overview's pixels (BGRA, `side` a side, of a world of `vertices` a side) that show the land
/// its markers come from.
#[must_use]
pub fn compose(
    retail: &[u8],
    (w, h): (usize, usize),
    bx: MarkerBox,
    overview: &[u8],
    side: usize,
    vertices: usize,
) -> Vec<u8> {
    let mut out = retail.to_vec();
    for py in bx.y0..=bx.y1.min(h - 1) {
        for px in bx.x0..=bx.x1.min(w - 1) {
            let ((e0, e1), (n0, n1)) = bx.cells_of(px, py);
            // The overview pixels whose centers fall in the span; north is up, so the northern
            // edge is the smaller row.
            let (xa, ya) = overview_at(e0, n1, vertices, side);
            let (xb, yb) = overview_at(e1, n0, vertices, side);
            let span = |a: f64, b: f64| -> (usize, usize) {
                let lo = a.ceil().max(0.0);
                let hi = (b.ceil() - 1.0).min(side as f64 - 1.0);
                // LINT-OK: inside the overview.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let (lo, hi) = (lo as usize, hi.max(lo) as usize);
                (lo.min(side - 1), hi.min(side - 1))
            };
            let ((x0, x1), (y0, y1)) = (span(xa, xb), span(ya, yb));
            let mut sum = [0u64; 3];
            let mut n = 0u64;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let k = (y * side + x) * 4;
                    sum[0] += u64::from(overview[k + 2]);
                    sum[1] += u64::from(overview[k + 1]);
                    sum[2] += u64::from(overview[k]);
                    n += 1;
                }
            }
            let k = (py * w + px) * 3;
            for c in 0..3 {
                // LINT-OK: a mean of bytes.
                #[allow(clippy::cast_possible_truncation)]
                let v = ((sum[c] + n / 2) / n.max(1)) as u8;
                out[k + c] = v;
            }
        }
    }
    out
}

/// A map picture drawn: its record, its pixels as red, green and blue a row at a time from the
/// top, and its width and height.
#[derive(Clone, PartialEq, Eq)]
pub struct Drawn {
    pub record: Vec<u8>,
    pub rgb: Vec<u8>,
    pub size: (usize, usize),
}

impl std::fmt::Debug for Drawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Drawn({}x{})", self.size.0, self.size.1)
    }
}

/// The map pages' picture of `grid`'s land, framed by the game's own picture `game` (its record,
/// 24-bit color): the game's picture made as many times as large as [`enlargement`] says for the
/// part of the world the land takes, with the land laid into its marker box.
///
/// # Errors
/// The game's picture doesn't read, isn't 24-bit color or is short; the grid holds no landblock.
pub fn draw(game: &[u8], grid: MapGrid) -> Result<Drawn, String> {
    let id = dereth_client_runtime::assets::MAP_PICTURE;
    let rs = RenderSurface::decode_payload(id, game)
        .map_err(|e| format!("the game's map picture: {e:?}"))?;
    if rs.format != PFID_R8G8B8 {
        return Err(format!(
            "the game's map picture is in pixel format {}, not {PFID_R8G8B8}",
            rs.format
        ));
    }
    let (w, h) = (rs.width as usize, rs.height as usize);
    let px = rs.payload(game).ok_or("the game's map picture is short")?;
    if px.len() != w * h * 3 {
        return Err("the game's map picture is not its size".into());
    }
    let grid = grid.finish_read()?;
    let rgb: Vec<u8> = px.chunks(3).flat_map(|p| [p[2], p[1], p[0]]).collect();
    let map = grid.prepare();
    let overview = map.page_overview();
    // The map pages stretch the part of the world the land takes over the whole box: the picture
    // is drawn twice as many times as large, so they show it at its own size on an interface
    // drawn up to twice as large.
    #[allow(clippy::cast_precision_loss)] // LINT-OK: 6123.
    let k = enlargement(map.frame().side, SIDE as f64);
    let frame = enlarge(&rgb, (w, h), k);
    let (w, h) = (w * k, h * k);
    let rgb = compose(
        &frame,
        (w, h),
        SHIPPED.scaled(k),
        &overview.bgra,
        OVERVIEW,
        VERTS,
    );
    let bgr: Vec<u8> = rgb.chunks(3).flat_map(|p| [p[2], p[1], p[0]]).collect();
    let rs = RenderSurface {
        width: u32::try_from(w).map_err(|e| e.to_string())?,
        height: u32::try_from(h).map_err(|e| e.to_string())?,
        ..rs
    };
    Ok(Drawn {
        record: rs.encode(&bgr),
        rgb,
        size: (w, h),
    })
}

#[cfg(test)]
#[path = "picture_tests.rs"]
mod tests;
