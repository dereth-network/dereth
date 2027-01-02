//! The land: every landblock's heights and ground, read once and kept, and the pictures of its
//! color and slope the ground is shaded from.
//!
//! The card holds the same words this does ([`Land::words`]) and makes the land's triangles from
//! them itself, so the whole island is some tens of megabytes, sent once. Far land is drawn with
//! fewer triangles and never looks coarser for it: its color and light come from pictures of the
//! whole land, one point a vertex, that shrink smoothly.
//!
//! A world's own land may be finer than retail's: each cell's side cut into a few steps, its
//! heights finer than the table's, and each square's cut said by its record. How a land is laid
//! out is its [`Form`], and the shaders are made for it.

use dereth_assets::{CellLandblock, Region};
use dereth_dat::ContainerEra;
use dereth_primitives::land_grid::{fine_height, LandGrid};
use dereth_primitives::{half, DataId};
use dereth_terrain::land::mesh::{cell_triangles, height_table, sw_to_ne_cut};
use rayon::prelude::*;

use crate::color::{average, lifted, Color, Colors};
use crate::files::{cell, portal, Files};

/// A landblock's side, in meters, and in cells.
pub const BLOCK: f32 = 192.0;
pub const CELLS: usize = 8;
/// A cell's side, in meters.
pub const CELL: f32 = 24.0;
/// The world's side in landblocks; the island fills all but the last row and column.
pub const BLOCKS: usize = 256;
/// The bit of a landblock's last word that says the files have it.
const THERE: u32 = 1 << 31;
/// The most steps a cell's side is cut into here. A whole land of more doesn't fit in what every
/// card takes at once, and is shown by the corners of its cells alone.
const FINEST: usize = 3;
/// The bit of a vertex of a finer land that says how the square north-east of it is cut.
const CUT: u32 = 0x80;
/// The kinds of ground a vertex can name, and the road's place after them.
const GROUNDS: usize = 32;
pub const ROAD: usize = GROUNDS;
/// The color of ground the files don't describe.
const NO_GROUND: Color = [128, 128, 128, 255];

/// The region every world's files describe their land in.
pub const REGION: DataId = DataId(0x1300_0000);

/// How a land's vertices lie, and how a landblock of it is kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    /// Squares along a cell's side: 1 in every retail world.
    pub steps: usize,
    /// Half of a road's width, in meters.
    pub road: f32,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            steps: 1,
            road: LandGrid::DEFAULT.road_width,
        }
    }
}

impl Form {
    /// Squares along a landblock's side.
    pub const fn squares(self) -> usize {
        CELLS * self.steps
    }

    /// Vertices along a landblock's side.
    pub const fn side(self) -> usize {
        self.squares() + 1
    }

    const fn vertices(self) -> usize {
        self.side() * self.side()
    }

    /// A square's side, in meters.
    pub fn span(self) -> f32 {
        #[allow(clippy::cast_precision_loss)] // up to 3
        let steps = self.steps as f32;
        CELL / steps
    }

    /// Where among a finer landblock's words those of its ground begin, after its heights.
    pub const fn looks(self) -> usize {
        self.vertices().div_ceil(2)
    }

    /// The words kept for a landblock, the last of them for the whole.
    pub const fn words(self) -> usize {
        1 + if self.steps == 1 {
            self.vertices()
        } else {
            self.looks() + self.vertices().div_ceil(4)
        }
    }

    /// The side of the pictures of the land, in points.
    pub const fn picture(self) -> usize {
        self.squares() * BLOCKS
    }
}

/// The land of a set of files.
#[derive(Clone, PartialEq)]
pub struct Land {
    pub form: Form,
    /// Into how many steps the files cut a cell's side.
    steps: usize,
    /// [`Form::words`] words for each of the 65,536 landblock numbers, about each vertex, east by
    /// east and north within it. On retail's grid that is a word: the file's ground word with the
    /// height's number above it. On a finer one it is half a word, the height's number and above it
    /// how far it is from there to the next; and after all of those a byte, the kind of ground and
    /// the road as the file has them and above them the square's cut. Then for each landblock the
    /// lowest and highest height's numbers, and whether the files have it.
    pub words: Vec<u32>,
    /// The height each height's number stands for, in meters.
    pub heights: [f32; 256],
    /// The color of each kind of ground, and of roads after them.
    pub grounds: [Color; GROUNDS + 1],
}

impl std::fmt::Debug for Land {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Land").finish_non_exhaustive()
    }
}

impl Default for Land {
    /// No land at all.
    fn default() -> Self {
        Self {
            form: Form::default(),
            steps: 1,
            words: vec![0; BLOCKS * BLOCKS * Form::default().words()],
            heights: [0.0; 256],
            grounds: [NO_GROUND; GROUNDS + 1],
        }
    }
}

impl Land {
    /// The whole land of `files`, read on this thread's pool.
    pub fn read(files: &dyn Files, region: &Region, colors: &Colors) -> Self {
        let (form, steps) = form(region);
        let mut words = vec![0; BLOCKS * BLOCKS * form.words()];
        words
            .par_chunks_mut(form.words())
            .enumerate()
            .for_each(|(block, words)| {
                // LINT-OK: 0 to 65,535.
                #[allow(clippy::cast_possible_truncation)]
                fill(files, form, steps, block as u16, words);
            });
        Self {
            form,
            steps,
            words,
            heights: height_table(region),
            grounds: grounds(files, region, colors),
        }
    }

    /// The land of the landblocks `blocks` of `files` alone, without its colors; nothing for files
    /// that describe no land.
    fn some(files: &dyn Files, blocks: &[u16]) -> Option<Self> {
        let region = region(files)?;
        let (form, steps) = form(&region);
        let mut out = Self {
            form,
            steps,
            words: vec![0; BLOCKS * BLOCKS * form.words()],
            heights: height_table(&region),
            grounds: [NO_GROUND; GROUNDS + 1],
        };
        out.read_again(files, blocks);
        Some(out)
    }

    /// Read `blocks` of `files` in place of what they were.
    pub fn read_again(&mut self, files: &dyn Files, blocks: &[u16]) {
        let (form, len) = (self.form, self.form.words());
        for &block in blocks {
            let at = usize::from(block) * len;
            let words = &mut self.words[at..at + len];
            words.fill(0);
            fill(files, form, self.steps, block, words);
        }
    }

    /// Whether the files have landblock `block`.
    pub fn has(&self, block: u16) -> bool {
        self.words[(usize::from(block) + 1) * self.form.words() - 1] & THERE != 0
    }

    /// The word of vertex `(x, y)` of `block`, of so many each way as the land's form has: its road
    /// and kind of ground as the file has them, in a finer land the cut, and from the third byte on
    /// its height's number, and how far it is from there to the next.
    fn vertex(&self, block: u16, x: usize, y: usize) -> u32 {
        let first = usize::from(block) * self.form.words();
        let i = x * self.form.side() + y;
        if self.form.steps == 1 {
            return self.words[first + i];
        }
        let height = self.words[first + i / 2] >> (16 * (i % 2)) & 0xFFFF;
        let look = self.words[first + self.form.looks() + i / 4] >> (8 * (i % 4)) & 0xFF;
        look | height << 16
    }

    /// The height of vertex `(x, y)` of `block`.
    pub fn height(&self, block: u16, x: usize, y: usize) -> f32 {
        self.height_of(self.vertex(block, x, y))
    }

    fn height_of(&self, word: u32) -> f32 {
        let [_, _, number, fine] = word.to_le_bytes();
        fine_height(&self.heights, number, fine)
    }

    /// Whether square `(x, y)` of `block` is cut from its south-west corner to its north-east.
    fn cut(&self, block: u16, x: usize, y: usize) -> bool {
        if self.form.steps == 1 {
            cut(block, x, y)
        } else {
            self.vertex(block, x, y) & CUT != 0
        }
    }

    /// The square along a landblock's side that `v` meters are in.
    fn square_of(&self, v: f32) -> usize {
        // LINT-OK: the squares of a landblock's side.
        #[allow(clippy::cast_precision_loss)]
        let last = (self.form.squares() - 1) as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let c = (v / self.form.span()).clamp(0.0, last) as usize;
        c
    }

    /// How far square `i` is from its landblock's edge, in meters.
    fn at(&self, i: usize) -> f32 {
        #[allow(clippy::cast_precision_loss)] // up to 24
        let v = i as f32 * self.form.span();
        v
    }

    /// The ground under `(x, y)` of `block`, in its own meters: how high it is there, and which
    /// way it faces, on the triangle the game stands things on.
    pub fn ground(&self, block: u16, x: f32, y: f32) -> (f32, glam::Vec3) {
        let (i, j) = (self.square_of(x), self.square_of(y));
        let (dx, dy) = (x - self.at(i), y - self.at(j));
        let [first, second] = self.triangles(block, i, j);
        // Cut from its south-west corner to its north-east, a square's first triangle is the one to
        // the south-east; cut the other way, the one to the south-west.
        let in_first = if self.cut(block, i, j) {
            dx >= dy
        } else {
            dx + dy <= self.form.span()
        };
        let [a, b, c] = if in_first { first } else { second };
        let n = (b - a).cross(c - a).normalize();
        let z = a.z - ((x - a.x) * n.x + (y - a.y) * n.y) / n.z;
        (z, n)
    }

    /// The two triangles of the square of `block` that `(x, y)` is in, counterclockwise from above.
    pub fn triangles_at(&self, block: u16, x: f32, y: f32) -> [[glam::Vec3; 3]; 2] {
        self.triangles(block, self.square_of(x), self.square_of(y))
    }

    fn triangles(&self, block: u16, i: usize, j: usize) -> [[glam::Vec3; 3]; 2] {
        let side = self.form.side();
        cell_triangles(side, i, j, self.cut(block, i, j)).map(|t| {
            t.map(|k| {
                let (vx, vy) = (k as usize / side, k as usize % side);
                glam::Vec3::new(self.at(vx), self.at(vy), self.height(block, vx, vy))
            })
        })
    }

    /// The land's color and slope at every vertex, as pictures the ground is shaded from.
    pub fn pictures(&self) -> Pictures {
        let (side, squares) = (self.form.picture(), self.form.squares());
        let last = side - squares;
        let vertex = |x: usize, y: usize| {
            // The far edge is the last landblock's; every other edge is the next one's.
            let split = |v: usize| {
                let b = (v / squares).min(BLOCKS - 2);
                (b, v - b * squares)
            };
            let ((bx, vx), (by, vy)) = (split(x.min(last)), split(y.min(last)));
            // LINT-OK: 0 to 254 each.
            #[allow(clippy::cast_possible_truncation)]
            let block = (bx << 8 | by) as u16;
            self.vertex(block, vx, vy)
        };
        let height = |x: usize, y: usize| self.height_of(vertex(x, y));
        let color = |x: usize, y: usize| {
            let w = vertex(x, y);
            let [r, g, b, _] = self.grounds[(w >> 2 & 0x1F) as usize].map(f32::from);
            [r, g, b, if w & 3 == 0 { 0.0 } else { 255.0 }]
        };
        let slope = |x: usize, y: usize| {
            let rise = |a: f32, b: f32| (a - b) / (2.0 * self.form.span());
            [
                rise(height(x + 1, y), height(x.saturating_sub(1), y)),
                rise(height(x, y + 1), height(x, y.saturating_sub(1))),
            ]
        };
        Pictures {
            // LINT-OK: averages of bytes.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            color: drawn(side, color, |p| p.map(|v| v.round() as u8)),
            // Steps of a 256th up to 8 are values a half float holds.
            slope: drawn(side, slope, |p| {
                p.map(|v| half::bits((v.clamp(-7.9, 7.9) * 256.0).round() / 256.0))
            }),
        }
    }
}

/// The land from above, a point a vertex, east along a row and north row by row, each with every
/// smaller size of itself down to one point.
pub struct Pictures {
    /// Red, green, blue, and whether a road runs there.
    pub color: Vec<Vec<[u8; 4]>>,
    /// How much the land rises to the east and to the north for a meter that way, in half floats.
    pub slope: Vec<Vec<[u16; 2]>>,
}

/// A picture of the land, `side` points a side, each made by `at` its place east and north, and every
/// half of it down to one point, each point the average of four; all as the card keeps them.
fn drawn<const N: usize, T: Copy + Default + Send>(
    side: usize,
    at: impl Fn(usize, usize) -> [f32; N] + Sync,
    keep: impl Fn([f32; N]) -> [T; N] + Sync,
) -> Vec<Vec<[T; N]>> {
    let average = |two: &[[f32; N]], row: &mut [[f32; N]], long: usize| {
        for (x, p) in row.iter_mut().enumerate() {
            *p = std::array::from_fn(|c| {
                [2 * x, 2 * x + 1, long + 2 * x, long + 2 * x + 1]
                    .iter()
                    .map(|&k| two[k][c])
                    .sum::<f32>()
                    * 0.25
            });
        }
    };
    // The largest is only kept as the card has it: two rows of it at a time make one of the next.
    let mut whole = vec![[T::default(); N]; side * side];
    let mut half = vec![[0.0; N]; side / 2 * (side / 2)];
    whole
        .par_chunks_mut(2 * side)
        .zip(half.par_chunks_mut(side / 2))
        .enumerate()
        .for_each(|(y, (to, row))| {
            let two: Vec<[f32; N]> = (0..2 * side)
                .map(|k| at(k % side, 2 * y + k / side))
                .collect();
            average(&two, row, side);
            for (to, p) in to.iter_mut().zip(two) {
                *to = keep(p);
            }
        });
    let mut out = vec![whole];
    let mut side = side / 2;
    loop {
        out.push(half.par_iter().map(|p| keep(*p)).collect());
        if side == 1 {
            return out;
        }
        let mut next = vec![[0.0; N]; side / 2 * (side / 2)];
        next.par_chunks_mut(side / 2)
            .enumerate()
            .for_each(|(y, row)| average(&half[2 * y * side..], row, side));
        (half, side) = (next, side / 2);
    }
}

/// How the land `region` describes is laid out, and into how many steps its files cut a cell's side.
fn form(region: &Region) -> (Form, usize) {
    let grid = region.land_defs.land_grid();
    let steps = grid.vertices_per_cell;
    let form = if (2..=FINEST).contains(&steps) {
        let road = grid.road_width;
        Form { steps, road }
    } else {
        Form::default()
    };
    (form, steps)
}

/// How high the ground of some landblocks is, without a view of them.
#[derive(Clone, Debug)]
pub struct Heights(Land);

impl Heights {
    /// Those of the landblocks `blocks` in `files`; nothing for files that describe no land. It
    /// reads each of them.
    #[must_use]
    pub fn of(files: &dyn Files, blocks: &[u16]) -> Option<Self> {
        Land::some(files, blocks).map(Self)
    }

    /// How high the ground is at `(x, y)` of the landblock `block`, in its own meters; nothing where
    /// none was read.
    #[must_use]
    pub fn at(&self, block: u16, x: f32, y: f32) -> Option<f32> {
        self.0.has(block).then(|| self.0.ground(block, x, y).0)
    }
}

/// Put `block` of `files`, if they have it and it is cut into as many `steps` as its world, into its
/// words, which are all zero.
fn fill(files: &dyn Files, form: Form, steps: usize, block: u16, words: &mut [u32]) {
    let land = cell::<CellLandblock>(files, DataId(u32::from(block) << 16 | 0xFFFF));
    let Some(lb) = land.filter(|lb| lb.vertex_steps() == steps) else {
        return;
    };
    let (mut lo, mut hi) = (u8::MAX, 0);
    if let (Some(fine), true) = (lb.grid_fine(), form.steps > 1) {
        let (side, looks) = (form.side(), form.looks());
        let vertices = lb.grid_terrain().iter().zip(lb.grid_height()).zip(fine);
        for (i, ((&t, &h), &f)) in vertices.enumerate() {
            let (x, y) = (i / side, i % side);
            let square = x + 1 < side && y + 1 < side;
            let cut = square && lb.cut(x, y).unwrap_or_default();
            let look = u32::from(t) & 0x7F | if cut { CUT } else { 0 };
            words[i / 2] |= u32::from(u16::from_le_bytes([h, f])) << (16 * (i % 2));
            words[looks + i / 4] |= look << (8 * (i % 4));
            // A part of the way to the next height, up or down.
            let (up, down) = (u8::from((1..128).contains(&f)), u8::from(f >= 128));
            lo = lo.min(h.saturating_sub(down));
            hi = hi.max(h.saturating_add(up));
        }
    } else {
        for (w, (&t, &h)) in words.iter_mut().zip(lb.terrain.iter().zip(&lb.height)) {
            *w = u32::from(t) | u32::from(h) << 16;
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    words[form.words() - 1] = u32::from(lo) | u32::from(hi) << 8 | THERE;
}

/// Whether cell `(x, y)` of `block` is cut from its south-west corner to its north-east, where the
/// files don't say.
fn cut(block: u16, x: usize, y: usize) -> bool {
    let global = |b: u16, c: usize| i32::from(b) * 8 + i32::try_from(c).unwrap_or(0);
    sw_to_ne_cut(global(block >> 8, x), global(block & 0xFF, y))
}

/// The color of each kind of ground, and of roads: the average of the picture it is drawn with.
fn grounds(files: &dyn Files, region: &Region, colors: &Colors) -> [Color; GROUNDS + 1] {
    let color = |kind: usize| {
        if let Some(merge) = &region.land_surf.tex_merge {
            let kind = u32::try_from(kind).unwrap_or(0);
            let d = merge.terrain_desc.iter().find(|d| d.terrain_type == kind);
            if let Some(d) = d {
                return colors.ground(files, d.tex_gid);
            }
        }
        shifted(&colors.noted(files), region, kind)
            .or_else(|| {
                // The files' own color for it, blue lowest.
                let [b, g, r, _] = region.terrain_types.get(kind)?.terrain_color.to_le_bytes();
                Some([r, g, b, 255])
            })
            .map_or(NO_GROUND, lifted)
    };
    let mut out = [NO_GROUND; GROUNDS + 1];
    out.par_iter_mut()
        .enumerate()
        .for_each(|(kind, ground)| *ground = color(kind));
    out
}

/// The color of ground `kind` in the files from before Throne of Destiny, which draw all ground
/// with a few pictures, each kind through a palette of its own.
fn shifted(files: &dyn Files, region: &Region, kind: usize) -> Option<Color> {
    let shift = region.land_surf.pal_shift.as_ref()?;
    // The road has no palette of its own there: the picture's ranges say which colors are road.
    let kind = u32::try_from(kind).ok()?;
    let (texture, palette) = shift.textures.iter().find_map(|t| {
        let (_, palette) = t.terrain_palettes.iter().find(|(k, _)| *k == kind)?;
        Some((t.tex_gid, *palette))
    })?;
    let bytes = files.portal(texture)?;
    let header = dereth_assets::RenderSurface::from_classic_texture(texture, &bytes).ok()?;
    let palette: dereth_assets::Palette = portal(files, palette)?;
    let classic = files.era(texture) == ContainerEra::Classic;
    let points: Vec<u8> = header
        .payload(&bytes)?
        .iter()
        .flat_map(|&i| {
            let at = if classic {
                usize::from(i)
            } else {
                usize::from(i) << 3
            };
            let argb = palette.colors_argb.get(at).copied().unwrap_or(0);
            let [b, g, r, _] = argb.to_le_bytes();
            [b, g, r, 255]
        })
        .collect();
    average(&points)
}

/// The region of `files`.
pub fn region(files: &dyn Files) -> Option<Region> {
    portal(files, REGION)
}

#[cfg(test)]
pub(crate) mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;
    use crate::toy::{Toy, HOME, NORTH};

    /// The land of a village whose home landblock is all hills.
    pub fn hills() -> (Land, CellLandblock, Region) {
        let mut files = Toy::village();
        let height = |x: u8, y: u8| (x % 5) * 11 + (y * 23) % 31;
        files.put_land(HOME, |x, y| (height(x, y), u16::from(x % 4) << 2));
        let region = region(&files).expect("a region");
        let land = Land::read(&files, &region, &Colors::default());
        let id = DataId(u32::from(HOME) << 16 | 0xFFFF);
        (land, cell(&files, id).expect("hills"), region)
    }

    #[test]
    fn the_ground_is_as_high_as_the_game_has_it() {
        use dereth_terrain::land::mesh::ground_height;
        let (land, block, region) = hills();
        for i in 0..2_000_u16 {
            let (x, y) = (f32::from(i % 50) * 3.91, f32::from(i / 50) * 4.87);
            let game = ground_height(&block, &region, HOME, x, y);
            let (height, normal) = land.ground(HOME, x, y);
            assert!(
                (height - game).abs() < 1e-3,
                "{height} not {game} at {x}, {y}"
            );
            assert!(normal.z > 0.0 && (normal.length() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn only_landblocks_the_files_have_are_land() {
        let (land, ..) = hills();
        assert!(land.has(HOME) && land.has(NORTH));
        assert!(!land.has(HOME - 1) && !land.has(0));
    }

    #[test]
    fn the_pictures_of_the_land_show_each_vertex_at_its_place() {
        let (land, block, _) = hills();
        let pictures = land.pictures();
        let row = |x: usize, y: usize| {
            let (bx, by) = (usize::from(HOME >> 8), usize::from(HOME & 0xFF));
            (by * CELLS + y) * Form::default().picture() + bx * CELLS + x
        };
        for (x, y) in (0..CELLS).flat_map(|x| (0..CELLS).map(move |y| (x, y))) {
            let kind = usize::from(block.terrain[x * 9 + y] >> 2 & 0x1F);
            let [r, g, b, road] = pictures.color[0][row(x, y)];
            assert_eq!([r, g, b, 255], land.grounds[kind], "{x}, {y}");
            assert_eq!(road, 0);
        }
        let [east, north] = pictures.slope[0][row(3, 5)].map(half::value);
        let rise = |a: (usize, usize), b: (usize, usize)| {
            (land.height(HOME, a.0, a.1) - land.height(HOME, b.0, b.1)) / 48.0
        };
        assert!((east - rise((4, 5), (2, 5))).abs() < 0.002);
        assert!((north - rise((3, 6), (3, 4))).abs() < 0.002);
        // Each size is half the one before, down to one point.
        let sides: Vec<usize> = pictures.color.iter().map(Vec::len).collect();
        assert_eq!(sides.first(), Some(&(2048 * 2048)));
        assert!(sides.windows(2).all(|s| s[0] == 4 * s[1]));
        assert_eq!(sides.last(), Some(&1));
    }
}
