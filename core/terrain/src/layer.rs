//! A world's scenery layer grown on the world's own land.
//!
//! A world whose portal holds a scenery layer (`dereth_scenery`) grows its landblocks by the layer
//! instead of by the region's scenes: the layer's tiles under a landblock are grown over the
//! world's own ground (its landblock meshes at full detail, its roads), clear of the objects its
//! landblocks place, and whatever they grow inside the landblock is its scenery. A tile reaches
//! across landblock edges, so it is grown once and kept, and every landblock under it takes its
//! own share.
//!
//! Frills come last in a landblock's scenery: they are drawn, and never collide.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use dereth_assets::world::CellLandblock;
use dereth_assets::Region;
use dereth_primitives::{DataId, Frame, Quat, Vec3};
use dereth_scenery::math::over_polygon;
use dereth_scenery::{grow_tile, Facet, Ground, KeptClear, Layer, Tile, TileInput};

use crate::consts::{BLOCK_LENGTH, CELL_SIZE};
use crate::land::mesh::LandblockMesh;
use crate::scenery::{on_road_in, outside_cell_index};

/// One landblock's land as the layer stands on it: its record and its mesh at full detail.
#[derive(Clone, Debug)]
pub struct LandBlock {
    pub lb: CellLandblock,
    pub mesh: LandblockMesh,
}

/// Where a world's land, its layer's tile records and its placed objects come from.
pub trait LandSource {
    /// Landblock `(bx, by)`'s land, or `None` past the world's edge.
    fn block(&self, bx: i32, by: i32) -> Option<Arc<LandBlock>>;
    /// The layer's tile `(tx, ty)`, read from its record; `None` where there is none.
    fn tile(&self, tx: u32, ty: u32) -> Option<Tile>;
    /// The objects landblock `(bx, by)` places outside, each its object and its frame in the
    /// landblock.
    fn placed(&self, bx: i32, by: i32) -> Vec<(DataId, Frame)>;
}

/// One object of a landblock's layer scenery.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerPlacement {
    /// The object that draws it (the layer's variant at an uneven scale).
    pub object: DataId,
    /// In the landblock's frame.
    pub frame: Frame,
    pub scale: f32,
    /// The outdoor land cell, 1 to 64.
    pub cell: u16,
    /// A decoration drawn only near the viewer, which never collides.
    pub frill: bool,
}

/// One object a tile grows, in world meters.
#[derive(Clone, Copy, Debug)]
struct Grown {
    x: f64,
    y: f64,
    z: f32,
    rotation: Quat,
    object: u32,
    scale: f32,
    frill: bool,
}

/// How many grown tiles are kept before the keep is emptied.
const KEPT_TILES: usize = 512;

/// A world's scenery layer, read from its head record, with the tiles it has grown.
pub struct LandLayer {
    layer: Layer,
    tiles: Mutex<Tiles>,
}

/// The tiles grown so far, by tile.
type Tiles = HashMap<(u32, u32), Arc<Vec<Grown>>>;

/// The landblocks a tile has read so far, by landblock.
type Blocks = std::cell::RefCell<HashMap<(i32, i32), Option<Arc<LandBlock>>>>;

impl std::fmt::Debug for LandLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LandLayer")
            .field("head", &self.layer.head.spacing)
            .finish_non_exhaustive()
    }
}

impl LandLayer {
    /// The world's layer, read from its head record.
    #[must_use]
    pub fn new(layer: Layer) -> Self {
        Self {
            layer,
            tiles: Mutex::new(HashMap::new()),
        }
    }

    /// The layer read from its head.
    #[must_use]
    pub const fn layer(&self) -> &Layer {
        &self.layer
    }

    /// Landblock `(bx, by)`'s scenery: everything the layer's tiles grow inside it, in growing
    /// order, the frills after the rest.
    #[must_use]
    pub fn block_scenery(
        &self,
        region: &Region,
        bx: i32,
        by: i32,
        src: &dyn LandSource,
    ) -> Vec<LayerPlacement> {
        let len = f64::from(self.layer.tile_length());
        let [ox, oy] = self.layer.head.origin.map(f64::from);
        let block = f64::from(BLOCK_LENGTH);
        let (x0, y0) = (f64::from(bx) * block, f64::from(by) * block);
        let span = |a: f64, o: f64| {
            // LINT-OK: tile numbers, a few thousand at most.
            #[allow(clippy::cast_possible_truncation)]
            let lo = ((a - o) / len).floor().max(0.0) as i64;
            #[allow(clippy::cast_possible_truncation)]
            let hi = ((a + block - o) / len).floor() as i64;
            lo..=hi
        };
        let mut solid = Vec::new();
        let mut frills = Vec::new();
        for tx in span(x0, ox) {
            for ty in span(y0, oy) {
                let (Ok(tx), Ok(ty)) = (u32::try_from(tx), u32::try_from(ty)) else {
                    continue;
                };
                for g in self.tile(region, tx, ty, src).iter() {
                    let (lx, ly) = (g.x - x0, g.y - y0);
                    if !(0.0..block).contains(&lx) || !(0.0..block).contains(&ly) {
                        continue;
                    }
                    // LINT-OK: a point inside one landblock.
                    #[allow(clippy::cast_possible_truncation)]
                    let (lx, ly) = (lx as f32, ly as f32);
                    let p = LayerPlacement {
                        object: DataId(g.object),
                        frame: Frame::new(Vec3::new(lx, ly, g.z), g.rotation),
                        scale: g.scale,
                        cell: outside_cell_index(lx, ly),
                        frill: g.frill,
                    };
                    if g.frill {
                        frills.push(p);
                    } else {
                        solid.push(p);
                    }
                }
            }
        }
        solid.extend(frills);
        solid
    }

    fn tile(&self, region: &Region, tx: u32, ty: u32, src: &dyn LandSource) -> Arc<Vec<Grown>> {
        if let Some(t) = self
            .tiles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(tx, ty))
        {
            return Arc::clone(t);
        }
        let grown = Arc::new(self.grow(region, tx, ty, src));
        let mut tiles = self.tiles.lock().unwrap_or_else(PoisonError::into_inner);
        if tiles.len() >= KEPT_TILES {
            tiles.clear();
        }
        tiles.insert((tx, ty), Arc::clone(&grown));
        grown
    }

    fn grow(&self, region: &Region, tx: u32, ty: u32, src: &dyn LandSource) -> Vec<Grown> {
        let head = &self.layer.head;
        let squares = head.squares;
        let read = |tx: u32, ty: u32| src.tile(tx, ty);
        let (kinds, water) = self.layer.tile_kinds(tx, ty, &read);
        if kinds.iter().all(Option::is_none) {
            return Vec::new();
        }
        let len = self.layer.tile_length();
        #[allow(clippy::cast_precision_loss)]
        let (ox, oy) = (
            f64::from(head.origin[0]) + f64::from(tx) * f64::from(len),
            f64::from(head.origin[1]) + f64::from(ty) * f64::from(len),
        );
        let ground = WorldGround {
            ox,
            oy,
            len,
            step: head.spacing - 0.0002,
            src,
            region,
            blocks: std::cell::RefCell::new(HashMap::new()),
        };
        let obstacles = ground.obstacles(&self.layer);
        let input = TileInput {
            tile: (tx, ty),
            squares: squares as usize,
            spacing: head.spacing,
            kinds: &kinds,
            obstacles: &obstacles,
            degrade: 1.0,
            water,
        };
        // Object 0 grows and keeps clear like any other, and is drawn by nothing.
        grow_tile(&input, &ground, &self.layer)
            .into_iter()
            .filter(|o| o.object != 0)
            .map(|o| Grown {
                x: ox + f64::from(o.origin.x),
                y: oy + f64::from(o.origin.y),
                z: o.origin.z,
                rotation: o.rotation,
                object: self.layer.drawn(o.object, o.scale),
                scale: o.scale.z,
                frill: o.frill,
            })
            .collect()
    }
}

/// The world's ground under one tile, in the tile's frame: its landblocks' meshes.
struct WorldGround<'a> {
    /// The tile's corner, world meters.
    ox: f64,
    oy: f64,
    len: f32,
    /// Where the tile's points stand apart: the lattice's spacing, as the generator steps it.
    step: f32,
    src: &'a dyn LandSource,
    region: &'a Region,
    blocks: Blocks,
}

impl WorldGround<'_> {
    /// The landblock holding tile point `(x, y)`, and the point in its frame.
    fn at(&self, x: f32, y: f32) -> Option<(Arc<LandBlock>, i32, i32, f32, f32)> {
        let block = f64::from(BLOCK_LENGTH);
        let (wx, wy) = (self.ox + f64::from(x), self.oy + f64::from(y));
        // LINT-OK: landblock numbers.
        #[allow(clippy::cast_possible_truncation)]
        let (bx, by) = ((wx / block).floor() as i32, (wy / block).floor() as i32);
        let land = self
            .blocks
            .borrow_mut()
            .entry((bx, by))
            .or_insert_with(|| self.src.block(bx, by))
            .clone()?;
        // LINT-OK: a point inside one landblock.
        #[allow(clippy::cast_possible_truncation)]
        let (lx, ly) = (
            (wx - f64::from(bx) * block) as f32,
            (wy - f64::from(by) * block) as f32,
        );
        Some((land, bx, by, lx, ly))
    }

    /// The square holding landblock point `(lx, ly)`.
    fn square(m: &LandblockMesh, lx: f32, ly: f32) -> (usize, usize) {
        let s = f32::from(m.vertex_steps.max(1));
        let size = CELL_SIZE / s;
        let n = m.squares_per_side();
        // LINT-OK: a square of the block, 0 to n - 1.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let q = |v: f32| ((v / size).floor().max(0.0) as usize).min(n - 1);
        (q(lx), q(ly))
    }

    /// The two triangles of landblock `(bx, by)`'s square `(i, j)`, in the tile's frame.
    fn facets(&self, land: &LandBlock, bx: i32, by: i32, i: usize, j: usize) -> [Facet; 2] {
        let block = f64::from(BLOCK_LENGTH);
        let m = &land.mesh;
        // LINT-OK: a corner of a landblock beside the tile, within a landblock of it.
        #[allow(clippy::cast_possible_truncation)]
        let (dx, dy) = (
            (f64::from(bx) * block - self.ox) as f32,
            (f64::from(by) * block - self.oy) as f32,
        );
        let (a, b) = m.cell_polygons(i, j);
        [a, b].map(|p| {
            let v = |k: usize| {
                let v = m.vertices[p.v[k] as usize];
                Vec3::new(v.x + dx, v.y + dy, v.z)
            };
            Facet::new(v(0), v(1), v(2))
        })
    }

    /// What the objects the tile's landblocks place keep clear, those standing on the tile.
    fn obstacles(&self, layer: &Layer) -> Vec<KeptClear> {
        let block = f64::from(BLOCK_LENGTH);
        let len = f64::from(self.len);
        // LINT-OK: landblock numbers.
        #[allow(clippy::cast_possible_truncation)]
        let range = |o: f64| ((o / block).floor() as i32)..=(((o + len) / block).floor() as i32);
        let mut out = Vec::new();
        for bx in range(self.ox) {
            for by in range(self.oy) {
                for (id, f) in self.src.placed(bx, by) {
                    let x = f64::from(bx) * block + f64::from(f.origin.x) - self.ox;
                    let y = f64::from(by) * block + f64::from(f.origin.y) - self.oy;
                    if !(0.0..len).contains(&x) || !(0.0..len).contains(&y) {
                        continue;
                    }
                    // LINT-OK: a point on the tile.
                    #[allow(clippy::cast_possible_truncation)]
                    let at = Vec3::new(x as f32, y as f32, f.origin.z);
                    out.push(layer.kept_clear(id.0, at, f.rotation));
                }
            }
        }
        out
    }
}

impl Ground for WorldGround<'_> {
    fn facet_at(&self, x: f32, y: f32) -> Option<Facet> {
        if !(0.0..self.len).contains(&x) || !(0.0..self.len).contains(&y) {
            return None;
        }
        let (land, bx, by, lx, ly) = self.at(x, y)?;
        let (i, j) = Self::square(&land.mesh, lx, ly);
        let p = [x, y, 0.0];
        self.facets(&land, bx, by, i, j)
            .into_iter()
            .find(|f| over_polygon(&f.corners(), p, true) || over_polygon(&f.corners(), p, false))
    }

    fn facets_near(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        f: &mut dyn FnMut(&Facet) -> bool,
    ) -> bool {
        // Every square any corner of the rectangle's grid of the finest squares touches: a
        // square is visited once by its first point.
        let step = CELL_SIZE / 4.0;
        let mut seen = std::collections::HashSet::new();
        let mut x = x0;
        loop {
            let mut y = y0;
            loop {
                if let Some((land, bx, by, lx, ly)) = self.at(x, y) {
                    let (i, j) = Self::square(&land.mesh, lx, ly);
                    if seen.insert((bx, by, i, j)) {
                        for facet in &self.facets(&land, bx, by, i, j) {
                            if !f(facet) {
                                return false;
                            }
                        }
                    }
                }
                if y >= y1 {
                    break;
                }
                y = (y + step).min(y1);
            }
            if x >= x1 {
                break;
            }
            x = (x + step).min(x1);
        }
        true
    }

    fn on_road(&self, x: f32, y: f32) -> bool {
        self.at(x, y)
            .is_some_and(|(land, _, _, lx, ly)| on_road_in(&land.lb, self.region, lx, ly))
    }

    fn point_height(&self, i: usize, j: usize) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let (x, y) = (
            (i as f32 * self.step).min(self.len - 0.001),
            (j as f32 * self.step).min(self.len - 0.001),
        );
        self.facet_at(x, y).map_or(0.0, |f| f.height(x, y, 0.0))
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (a world's scenery layer standing on the world's own land; the growth rules are held by the layer's own tests)

    use super::*;
    use dereth_scenery::layer::Head;
    use dereth_scenery::{Group, Member, Scene, SceneLevel, SceneryKind, WeightedScene};

    const SOLID: u32 = 0x0200_0001;
    const FRILL: u32 = 0x0200_0002;

    /// A region of land cells cut into three steps, its heights twice their index.
    fn region(table: &[f32; crate::consts::LAND_HEIGHT_TABLE_LEN]) -> Region {
        Region {
            id: DataId(0x1300_0000),
            region_number: 1,
            version: 0,
            region_name: String::new(),
            land_defs: dereth_assets::region::LandDefs {
                num_block_length: 255,
                num_block_width: 255,
                square_length: 24.0,
                lblock_length: 8,
                vertex_per_cell: 3,
                max_obj_height: 200.0,
                sky_height: 1000.0,
                road_width: 3.0,
                land_height_table: table.to_vec(),
            },
            game_time: dereth_assets::region::GameTime {
                zero_time_of_year: 0.0,
                zero_year: 0,
                day_length: 1.0,
                days_per_year: 1,
                year_spec: String::new(),
                times_of_day: Vec::new(),
                days_of_the_week: Vec::new(),
                seasons: Vec::new(),
            },
            parts_mask: 0,
            sky_info: None,
            sound_info: None,
            scene_info: None,
            terrain_types: Vec::new(),
            land_surf: dereth_assets::region::LandSurf {
                surf_type: 0,
                tex_merge: None,
                pal_shift: None,
            },
            region_misc: None,
        }
    }

    fn group(offset: (f32, f32), members: Vec<Member>) -> Group {
        Group {
            min_location: Vec3::new(offset.0, offset.1, 0.0),
            max_location: Vec3::new(offset.0, offset.1, 0.0),
            frequency: 1.0,
            min_scale: Vec3::new(1.0, 1.0, 1.0),
            max_scale: Vec3::new(1.0, 1.0, 1.0),
            min_slope: 1.0,
            max_slope: 0.0,
            above_dry_land_type: 3,
            members,
            ..Group::default()
        }
    }

    /// One kind whose scene places [`SOLID`] two meters east and three north of its point, and a
    /// frill five east and one north; on a 10 m lattice from the world's origin.
    fn layer() -> LandLayer {
        let scene = Scene {
            levels: vec![SceneLevel {
                min_distance: 1.0,
                ideal_distance: 1.0,
                max_distance: 1.0,
                members: vec![Member::Group(Box::new(group(
                    (2.0, 3.0),
                    vec![Member::Object(SOLID)],
                )))],
            }],
            decoration: Some(group((5.0, 1.0), vec![Member::Object(FRILL)])),
        };
        LandLayer::new(Layer::from_head(Head {
            spacing: 10.0,
            origin: [0.0, 0.0],
            squares: 16,
            kinds: vec![(
                "Lawn".to_owned(),
                SceneryKind {
                    scenes: vec![WeightedScene {
                        scene: 5,
                        frequency: 1.0,
                    }],
                },
            )],
            scenes: vec![(5, scene)],
            variants: Vec::new(),
            clearances: Vec::new(),
        }))
    }

    /// Flat land at 20 m, every landblock; the layer's points of kind 1 where `kind` says; and
    /// the objects `placed` places.
    struct Flat {
        region: Region,
        table: [f32; crate::consts::LAND_HEIGHT_TABLE_LEN],
        kind: fn(u32, u32) -> bool,
        placed: Vec<(i32, i32, Vec3)>,
    }

    impl Flat {
        fn new(kind: fn(u32, u32) -> bool) -> Self {
            let mut table = [0.0f32; crate::consts::LAND_HEIGHT_TABLE_LEN];
            for (i, v) in table.iter_mut().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                {
                    *v = 2.0 * i as f32;
                }
            }
            Self {
                region: region(&table),
                table,
                kind,
                placed: Vec::new(),
            }
        }
    }

    impl LandSource for Flat {
        fn block(&self, bx: i32, by: i32) -> Option<Arc<LandBlock>> {
            const SIDE: usize = 25;
            let lb = CellLandblock::from_dense(
                DataId(0x2020_FFFF),
                0,
                dereth_assets::world::DenseLand {
                    steps: 3,
                    terrain: vec![0u16; SIDE * SIDE].into(),
                    height: vec![10u8; SIDE * SIDE].into(),
                    split: vec![0u8; (24 * 24usize).div_ceil(8)].into(),
                    fine: dereth_assets::world::DenseLand::no_fine(3),
                },
            );
            let mesh = crate::land::mesh::generate_landblock_with_table(
                &lb,
                &self.region,
                &self.table,
                bx,
                by,
                1,
                dereth_landscape::Direction::InViewerBlock,
            );
            Some(Arc::new(LandBlock { lb, mesh }))
        }

        fn tile(&self, tx: u32, ty: u32) -> Option<Tile> {
            let mut kinds = vec![0u8; 256];
            for i in 0..16 {
                for j in 0..16 {
                    if (self.kind)(16 * tx + i, 16 * ty + j) {
                        kinds[(i * 16 + j) as usize] = 1;
                    }
                }
            }
            Some(Tile { water: None, kinds })
        }

        fn placed(&self, bx: i32, by: i32) -> Vec<(DataId, Frame)> {
            self.placed
                .iter()
                .filter(|p| (p.0, p.1) == (bx, by))
                .map(|p| (DataId(0x0200_0009), Frame::new(p.2, Quat::IDENTITY)))
                .collect()
        }
    }

    /// The lattice's step, as the generator stands a scene at its point.
    const STEP: f32 = 10.0 - 0.0002;

    #[test]
    fn a_landblock_takes_what_its_layer_grows_on_its_ground_the_frills_last() {
        let land = Flat::new(|x, y| (x, y) == (3, 4));
        let grown = layer().block_scenery(&land.region, 0, 0, &land);
        assert_eq!(grown.len(), 2, "{grown:?}");
        assert_eq!(grown[0].object, DataId(SOLID));
        assert!(!grown[0].frill);
        let at = grown[0].frame.origin;
        assert!((at.x - (3.0 * STEP + 2.0)).abs() < 1e-3, "{at:?}");
        assert!((at.y - (4.0 * STEP + 3.0)).abs() < 1e-3, "{at:?}");
        assert!((at.z - 20.0).abs() < 1e-3, "on the ground: {at:?}");
        assert_eq!(grown[0].cell, outside_cell_index(at.x, at.y));
        assert_eq!(grown[1].object, DataId(FRILL));
        assert!(grown[1].frill);
    }

    #[test]
    fn object_zero_keeps_its_place_and_is_never_placed() {
        // The layer's object is object 0: the scene still grows (its frill after it), but nothing
        // is placed for the object itself.
        let land = Flat::new(|x, y| (x, y) == (3, 4));
        let lay = layer();
        let mut head = lay.layer().head.clone();
        let Member::Group(g) = &mut head.scenes[0].1.levels[0].members[0] else {
            panic!("a group")
        };
        g.members[0] = Member::Object(0);
        let grown = LandLayer::new(Layer::from_head(head)).block_scenery(&land.region, 0, 0, &land);
        assert_eq!(grown.len(), 1, "{grown:?}");
        assert!(grown[0].frill);
    }

    #[test]
    fn a_tile_across_a_landblock_edge_gives_each_landblock_its_share() {
        // Point (20, 2) is the second tile's (4, 2), 160 + 4 steps east: in the second landblock.
        let land = Flat::new(|x, y| (x, y) == (20, 2));
        let lay = layer();
        assert!(lay.block_scenery(&land.region, 0, 0, &land).is_empty());
        let grown = lay.block_scenery(&land.region, 1, 0, &land);
        assert_eq!(grown.len(), 2, "{grown:?}");
        let x = grown[0].frame.origin.x;
        assert!((x - (160.0 + 4.0 * STEP + 2.0 - 192.0)).abs() < 1e-3, "{x}");
    }

    #[test]
    fn an_object_a_landblock_places_keeps_its_spot_clear_of_the_layers_growth() {
        let mut land = Flat::new(|x, y| (x, y) == (3, 4));
        land.placed
            .push((0, 0, Vec3::new(3.0 * STEP + 2.0, 4.0 * STEP + 3.0, 20.0)));
        let grown = layer().block_scenery(&land.region, 0, 0, &land);
        assert!(
            grown.iter().all(|g| g.frill),
            "the solid object is kept off the placed one's spot: {grown:?}"
        );
    }
}
