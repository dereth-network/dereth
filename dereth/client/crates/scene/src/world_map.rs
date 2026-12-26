//! The world map's picture, drawn from the landblocks of whichever data the client plays with.
//!
//! The picture draws three of its pixels to a landcell, [`SIDE`] to a side: the land in its
//! terrain's colour shaded by its relief, the roads, the sea with a lighter band along the shore,
//! and a grid line every five units. The colours are the original map's, by terrain name
//! ([`PALETTE`]), so the older data draws as the later does.
//!
//! A [`MapGrid`] holds the landblocks' vertices as read; [`MapGrid::prepare`] leaves out the
//! placeholder land and works out the shore and the shading once, into a [`WorldMap`], which draws
//! any window of the picture or the whole shrunk to [`OVERVIEW`], and says which part of the
//! picture the land takes ([`WorldMap::frame`]): a world whose land fills a corner of it is framed
//! to its land. [`MapBuild`] does the reading,
//! the preparing and the overview off the frame: on a thread of its own, or where there are no
//! threads a slice of each frame. It reads the landblocks' buildings too, for the places the map
//! names ([`places`]). The drawing both games' maps share (the light, the shrink, the build off
//! the frame) is [`dereth_map_picture`]'s. The map pages' picture of a world whose land is its own
//! is drawn from the same land ([`picture`]).

use std::collections::btree_map::{BTreeMap, Entry};
use std::sync::Arc;

use dereth_assets::world::{BuildInfo, CellLandblock};
use dereth_assets::{GfxObj, Region};
use dereth_dat::RetailDatStore;
use dereth_map_picture::build::OffFrame;
pub use dereth_map_picture::Pixels;

pub mod draw;
pub mod lines;
pub mod page;
pub mod picture;
pub mod places;
pub use dereth_client_contract::panels::map::MapFrame;
pub use places::{Building, Place, PlaceKind};

/// Landcell vertices to a side of the world.
pub const VERTS: usize = 2041;
const LAST: usize = VERTS - 1;
/// The picture's pixels to a landcell.
pub const CELL_PX: usize = 3;
/// The picture's side, in its pixels.
pub const SIDE: usize = VERTS * CELL_PX;
/// A tile's side, in the picture's pixels.
pub const TILE: usize = 512;
/// How many times as large the picture is drawn for the closest views.
pub const FINE: usize = 3;
/// The side of the whole picture shrunk.
pub const OVERVIEW: usize = 2048;
/// Landblocks to a side of the world.
const BLOCKS: i32 = 255;
/// A landcell's side, in metres.
const CELL_M: f32 = 24.0;
/// The open sea on a map page's picture ([`picture`]): plain, so that the pages find a world's land
/// on it by its color.
const PAGE_SEA: [u8; 3] = [112, 133, 159];
/// The grid lines' color there.
const PAGE_GRID: [u8; 3] = [72, 72, 72];

/// The open sea's color on a map page's picture.
#[must_use]
pub const fn sea_colour() -> [u8; 3] {
    PAGE_SEA
}

/// The grid lines' color on a map page's picture, drawn over land and sea alike, blended with it.
#[must_use]
pub const fn grid_colour() -> [u8; 3] {
    PAGE_GRID
}

/// The world's landcell vertices as the landblocks give them: the height, the terrain and whether
/// a road passes.
#[derive(Clone)]
pub struct MapGrid {
    /// Each terrain's name, by its index.
    names: Vec<String>,
    heights: [f32; 256],
    /// Height-table index, by vertex, row by row from the south.
    height: Vec<u8>,
    /// Terrain index, `u8::MAX` where no landblock was read.
    kind: Vec<u8>,
    road: Vec<bool>,
    /// How many landblocks were read.
    pub blocks: usize,
    /// The buildings the landblocks stand, as read.
    pub buildings: Vec<Building>,
    /// Where each of them stands and how it is turned, by its model.
    standing: Vec<Standing>,
    /// The ground each building's model covers.
    covers: BTreeMap<u32, Covers>,
}

/// A building as the landblock stands it: its model, its place in landcells from the world's
/// south-west corner, and which way its own east points.
#[derive(Clone, Copy, Debug)]
struct Standing {
    model: u32,
    at: [f32; 2],
    east: [f32; 2],
}

/// The ground a model covers about its own origin, in meters: its south-west and north-east.
#[derive(Clone, Copy, Debug)]
struct Covers([f32; 2], [f32; 2]);

impl std::fmt::Debug for MapGrid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapGrid")
            .field("terrains", &self.names.len())
            .field("blocks", &self.blocks)
            .finish_non_exhaustive()
    }
}

impl MapGrid {
    /// A world with no land, over terrains named `names` and the height table `heights`.
    #[must_use]
    pub fn new(names: Vec<String>, heights: [f32; 256]) -> Self {
        Self {
            names,
            heights,
            height: vec![0; VERTS * VERTS],
            kind: vec![u8::MAX; VERTS * VERTS],
            road: vec![false; VERTS * VERTS],
            blocks: 0,
            buildings: Vec::new(),
            standing: Vec::new(),
            covers: BTreeMap::new(),
        }
    }

    /// A world with no land, over the region's terrains and heights.
    #[must_use]
    pub fn of_region(region: &Region) -> Self {
        let names = region
            .terrain_types
            .iter()
            .map(|t| t.terrain_name.clone())
            .collect();
        Self::new(names, dereth_terrain::land::mesh::height_table(region))
    }

    /// Set vertex `(x, y)`, counted from the south-west: its terrain index, height-table index and
    /// road.
    pub fn set(&mut self, (x, y): (usize, usize), kind: u8, height: u8, road: bool) {
        if x <= LAST && y <= LAST {
            let i = y * VERTS + x;
            self.kind[i] = kind;
            self.height[i] = height;
            self.road[i] = road;
        }
    }

    /// Lay landblock `(bx, by)`'s vertices on the grid. On a finer grid a land cell corner is a road's
    /// when a road vertex lies nearer it than any other corner ([`dense_roads`]), so a road narrower
    /// than a land cell that passes between corners is drawn unbroken; a corner the next landblock
    /// shares keeps either block's road.
    pub fn add_landblock(&mut self, (bx, by): (usize, usize), land: &CellLandblock) {
        let dense = land.dense.as_deref().map(dense_roads);
        for x in 0..9 {
            for y in 0..9 {
                let kind = u8::try_from(land.terrain_type(x, y)).unwrap_or(u8::MAX);
                let height = land.height[x * 9 + y];
                let (vx, vy) = (bx * 8 + x, by * 8 + y);
                let road = match &dense {
                    Some(roads) => {
                        roads[x * 9 + y] || (vx <= LAST && vy <= LAST && self.road[vy * VERTS + vx])
                    }
                    None => land.road(x, y) != 0,
                };
                self.set((vx, vy), kind, height, road);
            }
        }
        self.blocks += 1;
    }

    /// Every landblock the store's cell file holds, laid on a grid over its region.
    ///
    /// # Errors
    /// The region does not read, or the cell file holds no landblock.
    pub fn read(store: &RetailDatStore) -> Result<Self, String> {
        let mut grid = Self::start_read(store)?;
        for bx in 0..BLOCKS {
            grid.read_column(store, bx);
        }
        grid.finish_read()
    }

    fn start_read(store: &RetailDatStore) -> Result<Self, String> {
        let region = dereth_world_data::landblock::load_region(store).map_err(|e| e.to_string())?;
        Ok(Self::of_region(&region))
    }

    /// Read the landblocks of column `bx`, south to north, and the buildings they stand.
    fn read_column(&mut self, store: &RetailDatStore, bx: i32) {
        use dereth_client_runtime::world_build::{read_landblock, read_lbi};
        for by in 0..BLOCKS {
            let Some(land) = read_landblock(store, bx, by) else {
                continue;
            };
            #[allow(clippy::cast_sign_loss)] // LINT-OK: both within 0..255.
            self.add_landblock((bx as usize, by as usize), &land);
            if land.lbi_exists == 0 {
                continue;
            }
            let Some(info) = read_lbi(store, bx, by) else {
                continue;
            };
            self.add_buildings((bx, by), &info.buildings, |model| {
                use dereth_assets::Decode as _;
                use dereth_primitives::AssetSource as _;
                let bytes = store.read(model).ok()?;
                GfxObj::decode_payload_in(store.era_of(model), model, &bytes).ok()
            });
        }
    }

    /// Add the buildings landblock `(bx, by)` stands, each at its place and drawn at the size of
    /// its model, which `model` reads; one whose model does not read is not drawn.
    pub fn add_buildings(
        &mut self,
        (bx, by): (i32, i32),
        buildings: &[BuildInfo],
        model: impl Fn(dereth_primitives::DataId) -> Option<GfxObj>,
    ) {
        for b in buildings {
            let at = (b.frame.origin.x, b.frame.origin.y);
            self.add_building((bx, by), b.id.0, at);
            let covers = match self.covers.entry(b.id.0) {
                Entry::Occupied(known) => Some(*known.get()),
                Entry::Vacant(new) => model(b.id).and_then(|m| covers(&m)).map(|c| *new.insert(c)),
            };
            if covers.is_some() {
                self.stand_building((bx, by), b.id.0, at, b.frame.rotation);
            }
        }
    }

    /// Add a building of `model` standing `(x, y)` meters into landblock `(bx, by)`.
    pub fn add_building(&mut self, (bx, by): (i32, i32), model: u32, (x, y): (f32, f32)) {
        // A landblock is 192 meters across and each step of the map coordinates 240 meters; 0 stands
        // 101.95 steps in.
        let unit = |block: i32, m: f32| (f64::from(block) * 192.0 + f64::from(m)) / 240.0 - 101.95;
        self.buildings.push(Building {
            model,
            ns: unit(by, y),
            ew: unit(bx, x),
        });
    }

    /// Stand `model` on the picture at `(x, y)` meters into landblock `(bx, by)`, turned by
    /// `turned`.
    fn stand_building(
        &mut self,
        (bx, by): (i32, i32),
        model: u32,
        (x, y): (f32, f32),
        turned: dereth_primitives::Quat,
    ) {
        #[allow(clippy::cast_precision_loss)] // LINT-OK: within 0..255.
        let cells = |block: i32, m: f32| block as f32 * 8.0 + m / CELL_M;
        let q = turned;
        // The model's own east on the map: buildings stand upright, so its length is all but 1.
        let east = [
            1.0 - 2.0 * (q.y * q.y + q.z * q.z),
            2.0 * (q.x * q.y + q.w * q.z),
        ];
        self.standing.push(Standing {
            model,
            at: [cells(bx, x), cells(by, y)],
            east,
        });
    }

    /// The ground each building covers. A bridge is a row of buildings, some of them on its banks
    /// and piers: one of a model that stands over water, beside one that does, is part of it.
    fn footprints(&self, water: &[bool]) -> Vec<lines::Footprint> {
        /// How near a bridge's pieces stand, in landcells.
        const BESIDE: f32 = 1.6;
        let mut models = Vec::new();
        let mut all: Vec<lines::Footprint> = Vec::new();
        for b in &self.standing {
            let Some(&Covers(low, high)) = self.covers.get(&b.model) else {
                continue;
            };
            let [ex, ey] = b.east;
            let middle = [0, 1].map(|c| (low[c] + high[c]) / 2.0 / CELL_M);
            let middle = [
                b.at[0] + middle[0] * ex - middle[1] * ey,
                b.at[1] + middle[0] * ey + middle[1] * ex,
            ];
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // LINT-OK: held to the world.
            let vertex = |v: f32| (v.max(0.0).round() as usize).min(LAST);
            models.push(b.model);
            all.push(lines::Footprint {
                middle,
                east: b.east,
                half: [0, 1].map(|c| (high[c] - low[c]) / 2.0 / CELL_M),
                over_water: self.wet(water, vertex(middle[1]) * VERTS + vertex(middle[0])),
            });
        }
        let mut over: BTreeMap<u32, Vec<[f32; 2]>> = BTreeMap::new();
        for (model, b) in models.iter().zip(&all).filter(|(_, b)| b.over_water) {
            over.entry(*model).or_default().push(b.middle);
        }
        let wet: Vec<[f32; 2]> = over.values().flatten().copied().collect();
        for (model, b) in models.iter().zip(&mut all) {
            b.over_water |= over.contains_key(model)
                && wet.iter().any(|at| {
                    (at[0] - b.middle[0]).abs() <= BESIDE && (at[1] - b.middle[1]).abs() <= BESIDE
                });
        }
        all
    }

    /// The places the buildings read name ([`places::places`]).
    #[must_use]
    pub fn places(&self) -> Vec<Place> {
        places::places(&self.buildings)
    }

    fn finish_read(self) -> Result<Self, String> {
        if self.blocks == 0 {
            return Err("the cell file holds no landblock".to_owned());
        }
        Ok(self)
    }

    /// Whether each terrain is water, by its index.
    fn water_kinds(&self) -> Vec<bool> {
        self.names
            .iter()
            .map(|n| n.to_ascii_lowercase().contains("water"))
            .collect()
    }

    /// Whether vertex `i` is water: a water terrain, or no landblock's.
    fn wet(&self, water: &[bool], i: usize) -> bool {
        water
            .get(usize::from(self.kind[i]))
            .copied()
            .unwrap_or(true)
    }

    /// Leave out the land no one was meant to see, as sea: each patch of land that reaches the
    /// world's edge, the four placeholder deserts in the far north, and any patch of a landblock's
    /// vertices or more that is all one terrain on dead-flat ground (the older data's sand in the
    /// far north; the real ones, islets, are a few dozen at most). Returns what it left out.
    pub fn drop_placeholder_land(&mut self) -> Vec<Placeholder> {
        /// The south-west corners of the placeholder deserts, east and north.
        const DESERTS: [(f64, f64); 4] =
            [(77.5, 78.5), (90.7, 69.1), (-102.0, 97.7), (-96.2, 98.1)];
        let water = self.water_kinds();
        let sea = self
            .names
            .iter()
            .position(|n| n == "WaterDeepSea")
            .or_else(|| water.iter().position(|w| *w))
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or(u8::MAX);
        let mut seen = vec![false; VERTS * VERTS];
        let mut patch: Vec<u32> = Vec::new();
        let mut dropped = Vec::new();
        for start in 0..VERTS * VERTS {
            if seen[start] || self.wet(&water, start) {
                continue;
            }
            seen[start] = true;
            patch.clear();
            patch.push(index(start));
            let mut next = 0;
            while next < patch.len() {
                let i = patch[next] as usize;
                next += 1;
                let (x, y) = (i % VERTS, i / VERTS);
                for ny in y.saturating_sub(1)..=(y + 1).min(LAST) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(LAST) {
                        let n = ny * VERTS + nx;
                        if !seen[n] && !self.wet(&water, n) {
                            seen[n] = true;
                            patch.push(index(n));
                        }
                    }
                }
            }
            let (mut x0, mut y0, mut x1, mut y1) = (VERTS, VERTS, 0, 0);
            let first = patch[0] as usize;
            let (mut flat, mut one_kind) = (true, true);
            for &i in &patch {
                let i = i as usize;
                let (x, y) = (i % VERTS, i / VERTS);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                flat &= self.heights[usize::from(self.height[i])]
                    == self.heights[usize::from(self.height[first])];
                one_kind &= self.kind[i] == self.kind[first];
            }
            let why = if x0 == 0 || y0 == 0 || x1 == LAST || y1 == LAST {
                Why::Edge
            } else if DESERTS
                .iter()
                .any(|&(e, n)| (at(x0) - e).abs() < 0.06 && (at(y0) - n).abs() < 0.06)
            {
                Why::Desert
            } else if flat && one_kind && patch.len() >= 81 {
                Why::Flat
            } else {
                continue;
            };
            for &i in &patch {
                self.kind[i as usize] = sea;
                self.road[i as usize] = false;
            }
            dropped.push(Placeholder {
                vertices: patch.len(),
                why,
                south_west: (at(x0), at(y0)),
                north_east: (at(x1), at(y1)),
            });
        }
        dropped
    }

    /// Each vertex's distance from the nearest land, in landcells: two chamfer passes. Past the
    /// band every distance draws alike.
    fn shore_distance(&self, water: &[bool]) -> Vec<f32> {
        dereth_map_picture::distance_from((VERTS, VERTS), draw::FAR_FROM_SHORE, |i| {
            !self.wet(water, i)
        })
    }

    /// Each vertex's light ([`draw::light`]).
    fn shading(&self) -> Vec<f32> {
        draw::light(|i| self.heights[usize::from(self.height[i])])
    }

    /// The land's bounds in the picture's pixels, the pixels its vertices are drawn in: west,
    /// north, east, south; `None` with no land.
    fn land_bounds(&self, water: &[bool]) -> Option<[f64; 4]> {
        let (mut x0, mut y0, mut x1, mut y1) = (VERTS, VERTS, 0, 0);
        for i in (0..VERTS * VERTS).filter(|&i| !self.wet(water, i)) {
            let (x, y) = (i % VERTS, i / VERTS);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        if x0 > x1 {
            return None;
        }
        // Vertex `v` is drawn as the three pixels from `3v` across, and from `3 (LAST - v)` down.
        #[allow(clippy::cast_precision_loss)] // LINT-OK: pixels within the picture.
        let px = |v: usize| (v * CELL_PX) as f64;
        Some([px(x0), px(LAST - y1), px(x1 + 1), px(LAST - y0 + 1)])
    }

    /// The square the map frames, with the placeholder land left out: the frame of the picture
    /// [`Self::prepare`] makes ([`WorldMap::frame`]), without drawing it.
    #[must_use]
    pub fn frame(mut self) -> Square {
        self.drop_placeholder_land();
        land_frame(self.land_bounds(&self.water_kinds()))
    }

    /// The placeholder land left out, and the shore and the shading worked out: everything the
    /// picture is drawn from.
    #[must_use]
    pub fn prepare(mut self) -> WorldMap {
        self.drop_placeholder_land();
        let water = self.water_kinds();
        let distance = self.shore_distance(&water);
        let light = self.shading();
        WorldMap::new(self, water, &distance, &light)
    }
}

/// Why a patch of land was left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// It reaches the world's edge.
    Edge,
    /// It is one of the placeholder deserts in the far north.
    Desert,
    /// It is a landblock or more of one terrain, with no rise or fall.
    Flat,
}

/// A patch of land left out: how many vertices, why, and its corners east and north.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placeholder {
    pub vertices: usize,
    pub why: Why,
    pub south_west: (f64, f64),
    pub north_east: (f64, f64),
}

/// Where vertex `v` stands on either axis, in the game's units.
fn at(v: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)] // LINT-OK: a vertex within 0..2041.
    let v = v as f64;
    v / 10.0 - 101.95
}

/// Vertex index `i` as the patches keep it.
fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// How much room the map's frame leaves about the land on each side, as a share of the land's
/// longer side.
pub const FRAME_MARGIN: f64 = 0.04;

/// A square of the picture, in its pixels: its west and north edges and its side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Square {
    pub x: f64,
    pub y: f64,
    pub side: f64,
}

impl Square {
    /// The whole picture.
    pub const WHOLE: Self = Self {
        x: 0.0,
        y: 0.0,
        #[allow(clippy::cast_precision_loss)] // LINT-OK: 6123.
        side: SIDE as f64,
    };

    /// The square of the world the picture's square shows, in map coordinates: a vertex is
    /// [`CELL_PX`] pixels and a tenth of a unit across, drawn from its own coordinate east and
    /// south, and the picture's rows run from the north.
    #[must_use]
    pub fn coords(self) -> MapFrame {
        #[allow(clippy::cast_precision_loss)] // LINT-OK: 3 and 2041.
        let (cell, verts) = (CELL_PX as f64, VERTS as f64);
        let px = cell * 10.0;
        MapFrame {
            west: self.x / px + at(0),
            south: (verts * cell - self.y - self.side) / px + at(0),
            side: self.side / px,
        }
    }
}

/// The part of the picture the map frames, from the land's bounds in the picture's pixels (west,
/// north, east, south; `None` with no land): a square about their middle, their longer side with
/// [`FRAME_MARGIN`] each way, held inside the picture; the whole picture when that square is as
/// large as it.
#[must_use]
pub fn land_frame(bounds: Option<[f64; 4]>) -> Square {
    let Some([west, north, east, south]) = bounds else {
        return Square::WHOLE;
    };
    let side = (east - west).max(south - north) * (1.0 + 2.0 * FRAME_MARGIN);
    if side >= Square::WHOLE.side {
        return Square::WHOLE;
    }
    let hold = |lo: f64| lo.clamp(0.0, Square::WHOLE.side - side);
    Square {
        x: hold((west + east - side) / 2.0),
        y: hold((north + south - side) / 2.0),
        side,
    }
}

/// For each land cell corner of a block's finer grid `d`, x major over 9 × 9: whether a road
/// vertex lies nearer it than any other corner (within half a land cell along each side).
fn dense_roads(d: &dereth_assets::world::DenseLand) -> [bool; 81] {
    let (steps, side) = (d.steps, d.side());
    let reach = steps / 2;
    let mut out = [false; 81];
    for (k, word) in d.terrain.iter().enumerate() {
        if word & 0x0003 == 0 {
            continue;
        }
        let (gx, gy) = (k / side, k % side);
        // The corners whose half cell holds this vertex.
        for cx in gx.saturating_sub(reach).div_ceil(steps)..=((gx + reach) / steps).min(8) {
            for cy in gy.saturating_sub(reach).div_ceil(steps)..=((gy + reach) / steps).min(8) {
                out[cx * 9 + cy] = true;
            }
        }
    }
    out
}

/// The ground `model` covers, from its corners.
fn covers(model: &GfxObj) -> Option<Covers> {
    let mut corners = model.vertex_array.vertices.iter().map(|v| v.position);
    let first = corners.next()?;
    let from = Covers([first.x, first.y], [first.x, first.y]);
    Some(corners.fold(from, |Covers(low, high), p| {
        Covers(
            [low[0].min(p.x), low[1].min(p.y)],
            [high[0].max(p.x), high[1].max(p.y)],
        )
    }))
}

/// The world as the picture is drawn from it, and the part of the picture the land takes.
#[derive(Debug)]
pub struct WorldMap {
    land: draw::Land,
    /// The part of the picture the map frames ([`land_frame`]).
    frame: Square,
}

impl WorldMap {
    fn new(grid: MapGrid, water: Vec<bool>, distance: &[f32], light: &[f32]) -> Self {
        let frame = land_frame(grid.land_bounds(&water));
        let lines = lines::Lines::new(&grid.road, &grid.footprints(&water));
        Self {
            land: draw::Land::new(&grid.names, water, grid.kind, distance, light, lines),
            frame,
        }
    }

    /// The part of the picture the map frames: the land with a margin about it ([`land_frame`]).
    #[must_use]
    pub const fn frame(&self) -> Square {
        self.frame
    }

    /// The whole picture `side` pixels a side, to draw from.
    #[must_use]
    pub const fn sheet(&self, side: usize) -> draw::Sheet<'_> {
        draw::Sheet {
            land: &self.land,
            side,
            page: false,
        }
    }

    /// The `w`×`h` window at pixel `(x0, y0)` of the picture made `times` as large.
    #[must_use]
    pub fn window_at(&self, times: usize, at: (usize, usize), size: (usize, usize)) -> Pixels {
        dereth_map_picture::window(&self.sheet(SIDE * times), at, size)
    }

    /// The `w`×`h` window of the picture at pixel `(x0, y0)`.
    #[must_use]
    pub fn window(&self, at: (usize, usize), size: (usize, usize)) -> Pixels {
        self.window_at(1, at, size)
    }

    /// Tile `(col, row)` of the picture made `times` as large: its [`TILE`]-pixel square there,
    /// short at the east and south.
    #[must_use]
    pub fn tile(&self, times: usize, (col, row): (usize, usize)) -> Pixels {
        self.window_at(times, (col * TILE, row * TILE), (TILE, TILE))
    }

    /// The whole picture `side` pixels a side, drawn at that size.
    #[must_use]
    pub fn whole(&self, side: usize) -> Pixels {
        self.window_of(self.sheet(side))
    }

    /// The whole picture drawn [`OVERVIEW`] a side.
    #[must_use]
    pub fn overview(&self) -> Pixels {
        self.whole(OVERVIEW)
    }

    /// The whole picture [`OVERVIEW`] a side as a map page's picture has it: the open sea plain.
    #[must_use]
    pub fn page_overview(&self) -> Pixels {
        self.window_of(draw::Sheet {
            page: true,
            ..self.sheet(OVERVIEW)
        })
    }

    fn window_of(&self, sheet: draw::Sheet<'_>) -> Pixels {
        dereth_map_picture::window(&sheet, (0, 0), (sheet.side, sheet.side))
    }
}

fn overview_pixels(bgra: Vec<u8>) -> Pixels {
    Pixels {
        width: u32::try_from(OVERVIEW).unwrap_or(0),
        height: u32::try_from(OVERVIEW).unwrap_or(0),
        bgra,
    }
}

/// A world map built: what tiles are drawn from, the overview when it was asked for, and the
/// places the data names.
#[derive(Debug)]
pub struct Built {
    pub map: Arc<WorldMap>,
    pub overview: Option<Pixels>,
    pub places: Arc<Vec<Place>>,
}

/// The work of a [`MapBuild`], a step at a time.
struct Steps {
    store: Arc<RetailDatStore>,
    overview: bool,
    stage: Stage,
}

enum Stage {
    Start,
    /// The landblocks read up to a column.
    Reading(MapGrid, i32),
    Placeholders(MapGrid),
    Shore(MapGrid),
    Shading(MapGrid, Vec<f32>),
    /// The overview drawn up to a row.
    Overview(Arc<WorldMap>, Arc<Vec<Place>>, Vec<u8>, usize),
    Done,
}

impl dereth_map_picture::build::Steps for Steps {
    type Done = Built;

    /// One step: a column of landblocks read, a stage of the preparing, or a band of the overview.
    /// `Some` once the build is done.
    fn step(&mut self) -> Option<Result<Built, String>> {
        let stage = std::mem::replace(&mut self.stage, Stage::Done);
        self.stage = match stage {
            Stage::Start => match MapGrid::start_read(&self.store) {
                Ok(grid) => Stage::Reading(grid, 0),
                Err(e) => return Some(Err(e)),
            },
            Stage::Reading(mut grid, bx) if bx < BLOCKS => {
                grid.read_column(&self.store, bx);
                Stage::Reading(grid, bx + 1)
            }
            Stage::Reading(grid, _) => match grid.finish_read() {
                Ok(grid) => Stage::Placeholders(grid),
                Err(e) => return Some(Err(e)),
            },
            Stage::Placeholders(mut grid) => {
                grid.drop_placeholder_land();
                Stage::Shore(grid)
            }
            Stage::Shore(grid) => {
                let distance = grid.shore_distance(&grid.water_kinds());
                Stage::Shading(grid, distance)
            }
            Stage::Shading(grid, distance) => {
                let light = grid.shading();
                let water = grid.water_kinds();
                let naming = places::Naming::read(&self.store);
                let places = Arc::new(places::places_named(&grid.buildings, &naming));
                let map = Arc::new(WorldMap::new(grid, water, &distance, &light));
                if !self.overview {
                    return Some(Ok(Built {
                        map,
                        overview: None,
                        places,
                    }));
                }
                Stage::Overview(map, places, vec![0; OVERVIEW * OVERVIEW * 4], 0)
            }
            Stage::Overview(map, places, mut bgra, row) if row < OVERVIEW => {
                let band = 16;
                let at = row * OVERVIEW * 4;
                let end = ((row + band) * OVERVIEW * 4).min(bgra.len());
                let sheet = map.sheet(OVERVIEW);
                for (r, out) in bgra[at..end].chunks_mut(OVERVIEW * 4).enumerate() {
                    dereth_map_picture::Rows::draw_row(&sheet, row + r, 0, out);
                }
                Stage::Overview(map, places, bgra, row + band)
            }
            Stage::Overview(map, places, bgra, _) => {
                return Some(Ok(Built {
                    map,
                    overview: Some(overview_pixels(bgra)),
                    places,
                }));
            }
            Stage::Done => return Some(Err("the map was built already".to_owned())),
        };
        None
    }

    /// Every step, the overview's bands shared among the machine's threads.
    #[cfg(not(target_arch = "wasm32"))]
    fn run(mut self) -> Result<Built, String> {
        loop {
            if let Stage::Overview(map, places, ..) = &self.stage {
                let (map, places) = (Arc::clone(map), Arc::clone(places));
                let overview = map.overview();
                return Ok(Built {
                    map,
                    overview: Some(overview),
                    places,
                });
            }
            if let Some(done) = self.step() {
                return done;
            }
        }
    }
}

/// A world map read, prepared and drawn off the frame.
pub struct MapBuild(OffFrame<Steps>);

impl std::fmt::Debug for MapBuild {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MapBuild")
    }
}

impl MapBuild {
    /// Build the map from `store`'s landblocks, with its overview when `overview` is set.
    #[must_use]
    pub fn start(store: Arc<RetailDatStore>, overview: bool) -> Self {
        let steps = Steps {
            store,
            overview,
            stage: Stage::Start,
        };
        Self(OffFrame::start("world map", steps))
    }

    /// The map, once it is built. Where there are no threads this is where a share of the frame's
    /// time builds it.
    pub fn poll(&mut self) -> Option<Result<Built, String>> {
        self.0.poll()
    }

    /// The map, waited for.
    ///
    /// # Errors
    /// The data holds no world, or the build's thread stopped.
    pub fn wait(self) -> Result<Built, String> {
        self.0.wait()
    }
}

/// The work of a [`FrameBuild`], a column of landblocks at a time.
struct FrameSteps {
    store: Arc<RetailDatStore>,
    grid: Option<(MapGrid, i32)>,
}

impl dereth_map_picture::build::Steps for FrameSteps {
    type Done = Square;

    fn step(&mut self) -> Option<Result<Square, String>> {
        match self.grid.take() {
            None => match MapGrid::start_read(&self.store) {
                Ok(grid) => self.grid = Some((grid, 0)),
                Err(e) => return Some(Err(e)),
            },
            Some((mut grid, bx)) if bx < BLOCKS => {
                grid.read_column(&self.store, bx);
                self.grid = Some((grid, bx + 1));
            }
            Some((grid, _)) => return Some(grid.finish_read().map(MapGrid::frame)),
        }
        None
    }
}

/// The square a world's map frames ([`MapGrid::frame`]), worked out off the frame from its
/// landblocks, for a map that frames the world without drawing the picture.
pub struct FrameBuild(OffFrame<FrameSteps>);

impl std::fmt::Debug for FrameBuild {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FrameBuild")
    }
}

impl FrameBuild {
    /// Work out the frame of `store`'s world.
    #[must_use]
    pub fn start(store: Arc<RetailDatStore>) -> Self {
        Self(OffFrame::start(
            "world map frame",
            FrameSteps { store, grid: None },
        ))
    }

    /// The frame, once it is worked out. Where there are no threads this is where a share of the
    /// frame's time works it out.
    pub fn poll(&mut self) -> Option<Result<Square, String>> {
        self.0.poll()
    }

    /// The frame, waited for.
    ///
    /// # Errors
    /// The data holds no world, or the build's thread stopped.
    pub fn wait(self) -> Result<Square, String> {
        self.0.wait()
    }
}

/// The frame a world's map pages take from its land: worked out once for each world whose map
/// asks for it, and handed on as the part of the world they show ([`MapFrame`]); `None` while it
/// is being worked out, for a world that does not ask, and where the land fills the world.
#[derive(Debug, Default)]
pub struct FrameKeeper {
    /// The data the frame is for, by its address.
    data: Option<usize>,
    build: Option<FrameBuild>,
    frame: Option<MapFrame>,
}

impl FrameKeeper {
    /// Whether no frame is being worked out: what [`Self::keep`] last answered stands.
    #[must_use]
    pub const fn settled(&self) -> bool {
        self.build.is_none()
    }

    /// The frame of `store`'s world when `wanted`, worked out the first time it is asked for and
    /// again for other data.
    pub fn keep(&mut self, store: &Arc<RetailDatStore>, wanted: bool) -> Option<MapFrame> {
        let data = Arc::as_ptr(store) as usize;
        if !wanted || self.data.is_some_and(|d| d != data) {
            *self = Self::default();
        }
        if !wanted {
            return None;
        }
        if self.data.is_none() {
            self.data = Some(data);
            self.build = Some(FrameBuild::start(Arc::clone(store)));
        }
        if let Some(build) = &mut self.build {
            match build.poll() {
                Some(Ok(square)) => {
                    self.build = None;
                    self.frame = (square != Square::WHOLE).then(|| square.coords());
                }
                Some(Err(e)) => {
                    tracing::warn!("the world map's frame was not worked out: {e}");
                    self.build = None;
                }
                None => {}
            }
        }
        self.frame
    }
}

#[cfg(test)]
#[path = "world_map_tests.rs"]
mod tests;
