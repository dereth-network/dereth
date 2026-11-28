//! Scenery: the trees, rocks, ferns and grass the landscape scatters over itself, placed the same
//! way on every client from the block's own data.
//!
//! Each vertex of a landblock names a scene through its terrain kind and its scene field: the
//! terrain kind's scenery list maps the field to a scenery kind, and a position hash picks one of
//! that kind's scenes by frequency. A scene is a list of objects, nested scenes and scatter groups;
//! a group is placed at a hashed offset with a hashed turn and scale, kept only where its rules
//! allow (on the block and off the road, within its slopes and heights, clear of what is already
//! there), and then places its own members relative to itself. Every choice is a hash of the
//! vertex's global coordinates and a running seed, so placements never depend on load order.
//!
//! A scene's decoration group places frills: small objects drawn only near the viewer, which
//! never keep anything else away.
//!
//! The block's own placed objects keep scenery away from their spot, or from the boxes and upright
//! cylinders their clearance properties describe about them ([`KeptClear`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use auberean_assets::entity::{Entity, EntityLookup};
use auberean_assets::property::{PropertyCollection, PropertyValue};
use auberean_assets::region::{SceneDesc, TerrainDesc};
use auberean_assets::visual::{ScatterGroup, Scene, SceneObject};
use auberean_primitives::{DataId, Quat, Vec3};
use dereth_scenery::hash::scene_fraction;
use dereth_scenery::math::over_polygon;
use dereth_scenery::Facet;

use crate::land::LandConstants;
use crate::place::DRAWN_KINDS;
use crate::terrain::TerrainBlock;

/// Where the scenes come from.
pub trait SceneSource {
    fn scene(&self, id: DataId) -> Option<Arc<Scene>>;
}

/// One object the landscape places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneryObject {
    /// The record placed (a setup, a visual description or an entity).
    pub object: DataId,
    /// In the block's frame.
    pub origin: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    /// A decoration drawn only near the viewer.
    pub frill: bool,
}

/// What placing one block's scenery reads.
#[derive(Clone, Copy, Debug)]
pub struct SceneryInput<'a> {
    pub land: &'a LandConstants,
    pub terrain: &'a TerrainDesc,
    pub scenes: &'a SceneDesc,
    /// The block's vertex words.
    pub vertices: &'a [u32],
    pub block: &'a TerrainBlock,
    /// The block's own placed objects: scenery keeps its clearance from where they stand, or from
    /// what they ask to be kept clear.
    pub obstacles: &'a [KeptClear],
    /// The scenery distance preference, 0 to 1: which of a scene's levels applies.
    pub degrade: f32,
    /// The height of the block's water surface, if it has water.
    pub water: Option<f32>,
}

/// The property group of an object's clearance properties.
pub const CLEARANCE_GROUP: u32 = 0x4000_0009;

/// The clearance properties: the four boxes' least corners, then their greatest corners; the two
/// cylinders' radii, base centers and heights.
const BOX_MIN: u32 = 0x4000_0028;
const BOX_MAX: u32 = 0x4000_002C;
const CYLINDER_RADIUS: u32 = 0x4000_0030;
const CYLINDER_CENTER: u32 = 0x4000_0032;
const CYLINDER_HEIGHT: u32 = 0x4000_0034;

/// An upright cylinder an object keeps clear, in its own frame.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ClearCylinder {
    /// The center of its base.
    pub low: Vec3,
    pub height: f32,
    pub radius: f32,
}

/// A placed object as scenery keeps clear of it: its spot (its frame's origin), or the boxes and
/// upright cylinders about it, in its own frame, that its clearance properties set.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptClear {
    pub origin: Vec3,
    pub rotation: Quat,
    /// Least and greatest corners.
    pub boxes: Vec<(Vec3, Vec3)>,
    pub cylinders: Vec<ClearCylinder>,
}

impl KeptClear {
    /// An object standing at `origin`, turned by `rotation`, keeping clear what the clearance group
    /// of `properties` (its own with its ancestors' beneath) sets: each box's corners and each
    /// cylinder's radius, base and height by their own property (the first to fourth box, the
    /// first and second cylinder). A box or cylinder any property names is there, with every one
    /// before it, its other measures zero until set; a value of another type sets nothing.
    // D2-03675, D2-03639, D2-12456, D2-12462, D2-12457, D2-12458, D2-12459, D2-12460, D2-12461
    #[must_use]
    pub fn of_entity(
        origin: Vec3,
        rotation: Quat,
        properties: Option<&PropertyCollection>,
    ) -> Self {
        let mut c = Self {
            origin,
            rotation,
            boxes: Vec::new(),
            cylinders: Vec::new(),
        };
        let Some(group) = properties.and_then(|p| p.group(CLEARANCE_GROUP)) else {
            return c;
        };
        for p in &group.properties {
            let vector = match p.value {
                PropertyValue::Vector(v) => Some(v),
                _ => None,
            };
            let float = match p.value {
                PropertyValue::Float(f) => Some(f),
                _ => None,
            };
            let at = |base: u32, n: u32| {
                p.id.checked_sub(base)
                    .filter(|k| *k < n)
                    .and_then(|k| usize::try_from(k).ok())
            };
            if let Some(k) = at(BOX_MIN, 4) {
                grow(&mut c.boxes, k);
                if let Some(v) = vector {
                    c.boxes[k].0 = v;
                }
            } else if let Some(k) = at(BOX_MAX, 4) {
                grow(&mut c.boxes, k);
                if let Some(v) = vector {
                    c.boxes[k].1 = v;
                }
            } else if let Some(k) = at(CYLINDER_RADIUS, 2) {
                grow(&mut c.cylinders, k);
                if let Some(f) = float {
                    c.cylinders[k].radius = f;
                }
            } else if let Some(k) = at(CYLINDER_CENTER, 2) {
                grow(&mut c.cylinders, k);
                if let Some(v) = vector {
                    c.cylinders[k].low = v;
                }
            } else if let Some(k) = at(CYLINDER_HEIGHT, 2) {
                grow(&mut c.cylinders, k);
                if let Some(f) = float {
                    c.cylinders[k].height = f;
                }
            }
        }
        c
    }

    /// What the entities a landblock places keep clear of its scenery: each drawn one at its spot,
    /// keeping clear what its total properties (its own over its ancestors') ask.
    #[must_use]
    pub fn of_placed(entities: &[Entity], lookup: EntityLookup<'_>) -> Vec<Self> {
        entities
            .iter()
            .filter(|e| e.kind.is_some_and(|k| DRAWN_KINDS.contains(&k)))
            .filter_map(|e| {
                let f = e.offset.as_ref()?.frame;
                let total = e.total_properties(lookup);
                Some(Self::of_entity(f.origin, f.rotation, Some(&total)))
            })
            .collect()
    }
}

/// Grow `v` with zeroed entries until it holds an entry `k`.
fn grow<T: Default>(v: &mut Vec<T>, k: usize) {
    while v.len() <= k {
        v.push(T::default());
    }
}

/// The scene a vertex grows: its terrain kind's scenery for its scene field (or the kind's
/// default), and of that scenery kind's scenes the one the hash picks by frequency.
// D2-07448, D2-12395, D2-07433
#[must_use]
pub fn vertex_scene(
    terrain: &TerrainDesc,
    scenes: &SceneDesc,
    terrain_kind: u32,
    scene_field: u32,
    pick: f32,
) -> Option<DataId> {
    let kind = scenery_kind(terrain, terrain_kind, scene_field)?;
    let st = scenes.scene_types.iter().find(|s| s.index == kind)?;
    dereth_scenery::pick_scene(&layer_kind(st), pick).map(DataId)
}

/// The scenery kind a vertex of `terrain_kind` with `scene_field` grows: its terrain kind's (or
/// the default terrain kind's) scenery for the field, else that kind's default scenery.
#[must_use]
pub fn scenery_kind(terrain: &TerrainDesc, terrain_kind: u32, scene_field: u32) -> Option<u32> {
    let kind = terrain
        .terrains
        .iter()
        .find(|t| t.index == terrain_kind)
        .or(terrain.default_terrain.as_ref())?;
    let scenery = kind
        .scenery
        .iter()
        .find(|s| s.index == scene_field)
        .or(kind.default_scenery.as_ref())?;
    Some(scenery.kind)
}

/// The lowest scene field under which `terrain_kind` grows nothing whatever the hash picks: its
/// scenery kind holds no scene, or only scenes with nothing in them. `None` when it grows something
/// under every field a vertex word can hold.
#[must_use]
pub fn barren_field(
    terrain: &TerrainDesc,
    scenes: &SceneDesc,
    source: &dyn SceneSource,
    terrain_kind: u32,
) -> Option<u32> {
    let kind = terrain
        .terrains
        .iter()
        .find(|t| t.index == terrain_kind)
        .or(terrain.default_terrain.as_ref())?;
    let empty = |id: DataId| {
        id.is_none()
            || source.scene(id).is_some_and(|s| {
                s.decoration.is_none() && s.levels.iter().all(|l| l.objects.is_empty())
            })
    };
    (0..SCENE_FIELDS).find(|field| {
        let scenery = kind
            .scenery
            .iter()
            .find(|s| s.index == *field)
            .or(kind.default_scenery.as_ref());
        let Some(scenery) = scenery else {
            return true;
        };
        scenes
            .scene_types
            .iter()
            .find(|s| s.index == scenery.kind)
            .is_none_or(|st| st.scenes.iter().all(|s| empty(s.scene)))
    })
}

/// How many values a vertex word's scene field can hold, at the data's five bits.
const SCENE_FIELDS: u32 = 32;

/// The scene each vertex of block `(bx, by)` grows, in the vertices' order (x-major), from the
/// block's vertex words: what the client keeps of a block it may stand near, and asks the data
/// cache for. `None` for a vertex that grows none.
// D2-03732
#[must_use]
pub fn vertex_scenes(
    land: &LandConstants,
    terrain: &TerrainDesc,
    scenes: &SceneDesc,
    (bx, by): (u32, u32),
    vertices: &[u32],
) -> Vec<Option<DataId>> {
    let per_block = u32::try_from(land.grid().squares_per_side()).unwrap_or(0);
    let side = land.grid().vertices_per_side();
    (0..side * side)
        .map(|k| {
            let word = *vertices.get(k)?;
            let (i, j) = (
                u32::try_from(k / side).unwrap_or(0),
                u32::try_from(k % side).unwrap_or(0),
            );
            let (x, y) = (per_block * bx + i, per_block * by + j);
            vertex_scene(
                terrain,
                scenes,
                land.word.terrain.of(word),
                land.word.scene.of(word),
                scene_fraction(x, y),
            )
        })
        .collect()
}

fn v3(v: Vec3) -> dereth_primitives::Vec3 {
    dereth_primitives::Vec3::new(v.x, v.y, v.z)
}

fn ac2_v3(v: dereth_primitives::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

/// A scenery kind's scenes as the layer's generator takes them.
#[must_use]
pub fn layer_kind(st: &auberean_assets::region::SceneryKind) -> dereth_scenery::SceneryKind {
    dereth_scenery::SceneryKind {
        scenes: st
            .scenes
            .iter()
            .map(|s| dereth_scenery::WeightedScene {
                scene: s.scene.0,
                frequency: s.frequency,
            })
            .collect(),
    }
}

/// A scene's members as the layer's generator takes them: a record of kind 3 a nested scene,
/// any other an object.
fn layer_members(objects: &[SceneObject]) -> Vec<dereth_scenery::Member> {
    objects
        .iter()
        .map(|o| match o {
            SceneObject::Record { kind: 3, id } => dereth_scenery::Member::Scene(id.0),
            SceneObject::Record { id, .. } => dereth_scenery::Member::Object(id.0),
            SceneObject::Group(g) => dereth_scenery::Member::Group(Box::new(layer_group(g))),
        })
        .collect()
}

/// A scatter group as the layer's generator takes it.
#[must_use]
pub fn layer_group(g: &ScatterGroup) -> dereth_scenery::Group {
    dereth_scenery::Group {
        min_location: v3(g.min_location),
        max_location: v3(g.max_location),
        min_rotation: g.min_rotation,
        max_rotation: g.max_rotation,
        frequency: g.frequency,
        min_scale: v3(g.min_scale),
        max_scale: v3(g.max_scale),
        scale_depth: g.scale_depth,
        min_slope: g.min_slope,
        max_slope: g.max_slope,
        align: g.align,
        orient: g.orient,
        min_above_dry_land: g.min_above_dry_land,
        max_above_dry_land: g.max_above_dry_land,
        min_above_water: g.min_above_water,
        max_above_water: g.max_above_water,
        min_below_water: g.min_below_water,
        max_below_water: g.max_below_water,
        min_water_depth: g.min_water_depth,
        max_water_depth: g.max_water_depth,
        min_below_ground: g.min_below_ground,
        max_below_ground: g.max_below_ground,
        clearance_radius: g.clearance_radius,
        check_slope_radius: g.check_slope_radius,
        scale_check_radius: g.scale_check_radius,
        min_slope_in_radius: g.min_slope_in_radius,
        max_slope_in_radius: g.max_slope_in_radius,
        align_max_heading_offset: g.align_max_heading_offset,
        max_objects: g.max_objects,
        scale_subobject_locations: g.scale_subobject_locations,
        scale_subobject_sizes: g.scale_subobject_sizes,
        rotate_subobjects_for_location: g.rotate_subobjects_for_location,
        rotate_subobjects_for_orientation: g.rotate_subobjects_for_orientation,
        scale_clearance: g.scale_clearance,
        skip_position_check: g.skip_position_check,
        radius_in_3d: g.radius_in_3d,
        height_relative: g.height_relative,
        scale_type: g.scale_type,
        above_dry_land_type: g.above_dry_land_type,
        above_water_type: g.above_water_type,
        below_water_type: g.below_water_type,
        water_depth_type: g.water_depth_type,
        below_ground_type: g.below_ground_type,
        members: layer_members(&g.objects),
    }
}

/// A scene as the layer's generator takes it.
#[must_use]
pub fn layer_scene(s: &Scene) -> dereth_scenery::Scene {
    dereth_scenery::Scene {
        levels: s
            .levels
            .iter()
            .map(|l| dereth_scenery::SceneLevel {
                min_distance: l.min_distance,
                ideal_distance: l.ideal_distance,
                max_distance: l.max_distance,
                members: layer_members(&l.objects),
            })
            .collect(),
        decoration: s.decoration.as_ref().map(layer_group),
    }
}

impl KeptClear {
    /// What it keeps clear, as the layer's generator takes it.
    #[must_use]
    pub fn layer(&self) -> dereth_scenery::KeptClear {
        dereth_scenery::KeptClear {
            origin: v3(self.origin),
            rotation: dereth_primitives::Quat::new(
                self.rotation.w,
                self.rotation.x,
                self.rotation.y,
                self.rotation.z,
            ),
            boxes: self.boxes.iter().map(|(a, b)| (v3(*a), v3(*b))).collect(),
            cylinders: self
                .cylinders
                .iter()
                .map(|c| dereth_scenery::ClearCylinder {
                    low: v3(c.low),
                    height: c.height,
                    radius: c.radius,
                })
                .collect(),
        }
    }
}

/// The region's scenery kinds and the scene records, as the layer's generator asks for them, each
/// made once.
struct Ac2Source<'a> {
    scenes: &'a SceneDesc,
    source: &'a dyn SceneSource,
    kinds: RefCell<HashMap<u32, Option<Arc<dereth_scenery::SceneryKind>>>>,
    made: RefCell<HashMap<u32, Option<Arc<dereth_scenery::Scene>>>>,
}

impl dereth_scenery::Source for Ac2Source<'_> {
    fn kind(&self, id: u32) -> Option<Arc<dereth_scenery::SceneryKind>> {
        self.kinds
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| {
                self.scenes
                    .scene_types
                    .iter()
                    .find(|s| s.index == id)
                    .map(|st| Arc::new(layer_kind(st)))
            })
            .clone()
    }

    fn scene(&self, id: u32) -> Option<Arc<dereth_scenery::Scene>> {
        if let Some(s) = self.made.borrow().get(&id) {
            return s.clone();
        }
        let s = self
            .source
            .scene(DataId(id))
            .map(|s| Arc::new(layer_scene(&s)));
        self.made.borrow_mut().insert(id, s.clone());
        s
    }
}

/// A block's own ground: its triangles at full detail, its road and its vertices' heights.
struct Ac2Ground<'a> {
    input: &'a SceneryInput<'a>,
    facets: Vec<Facet>,
}

impl Ac2Ground<'_> {
    fn squares(&self) -> usize {
        self.input.block.geometry.squares_per_side
    }

    /// Whether square `(sx, sy)` is over a hole in the land: it has no ground.
    fn hole(&self, sx: usize, sy: usize) -> bool {
        let g = &self.input.block.geometry;
        g.holes
            .get(sx * g.squares_per_side + sy)
            .copied()
            .unwrap_or(false)
    }
}

impl dereth_scenery::Ground for Ac2Ground<'_> {
    /// Of the triangles of the land cell holding `(x, y)`, its squares taken x-major and each
    /// square's two in order, the first it lies over (within the band). A square over a hole has
    /// no ground.
    // D2-03823
    fn facet_at(&self, x: f32, y: f32) -> Option<Facet> {
        let n = self.squares();
        let cell = self.input.land.grid().cell_length;
        let per = n / self.input.land.grid().cells_per_side;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (cx, cy) = ((x / cell).floor() as isize, (y / cell).floor() as isize);
        let (cx, cy) = (usize::try_from(cx).ok()?, usize::try_from(cy).ok()?);
        if (cx + 1) * per > n || (cy + 1) * per > n {
            return None;
        }
        let p = [x, y, 0.0];
        for sx in cx * per..(cx + 1) * per {
            for sy in cy * per..(cy + 1) * per {
                if self.hole(sx, sy) {
                    continue;
                }
                let k = 2 * (sx * n + sy);
                if let Some(f) = self.facets[k..k + 2]
                    .iter()
                    .find(|f| over_polygon(&f.corners(), p, true))
                {
                    return Some(*f);
                }
            }
        }
        None
    }

    /// The triangles of every land cell the rectangle reaches, holes left out.
    fn facets_near(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        f: &mut dyn FnMut(&Facet) -> bool,
    ) -> bool {
        let n = self.squares();
        let cell = self.input.land.grid().cell_length;
        let per = n / self.input.land.grid().cells_per_side;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let c = |v: f32| (v / cell).floor() as usize;
        for cx in c(x0)..=c(x1) {
            for cy in c(y0)..=c(y1) {
                for sx in cx * per..(cx + 1) * per {
                    for sy in cy * per..(cy + 1) * per {
                        if self.hole(sx, sy) {
                            continue;
                        }
                        let k = 2 * (sx * n + sy);
                        for facet in &self.facets[k..k + 2] {
                            if !f(facet) {
                                return false;
                            }
                        }
                    }
                }
            }
        }
        true
    }

    fn on_road(&self, x: f32, y: f32) -> bool {
        on_road(
            self.input.land,
            self.input.block.geometry.vertices_per_side,
            self.input.vertices,
            x,
            y,
        )
    }

    fn point_height(&self, i: usize, j: usize) -> f32 {
        let g = &self.input.block.geometry;
        g.vertices[i * g.vertices_per_side + j].z
    }
}

/// Every scenery object of one landblock, in placement order: the block's vertices as a tile of
/// the scenery layer's generator, over the block's own ground.
// D2-03693, D2-03695
#[must_use]
pub fn block_scenery(input: &SceneryInput<'_>, source: &dyn SceneSource) -> Vec<SceneryObject> {
    let geo = &input.block.geometry;
    let n = geo.squares_per_side;
    let side = geo.vertices_per_side;
    let mut facets = Vec::with_capacity(2 * n * n);
    for sx in 0..n {
        for sy in 0..n {
            let v = |i: usize, j: usize| geo.vertices[i * side + j];
            let (sw, se, nw, ne) = (v(sx, sy), v(sx + 1, sy), v(sx, sy + 1), v(sx + 1, sy + 1));
            if geo.sw_to_ne_cut[sx * n + sy] {
                facets.push(Facet::new(sw, se, ne));
                facets.push(Facet::new(sw, ne, nw));
            } else {
                facets.push(Facet::new(sw, se, nw));
                facets.push(Facet::new(ne, nw, se));
            }
        }
    }
    let ground = Ac2Ground { input, facets };
    let kinds: Vec<Option<u32>> = (0..side * side)
        .map(|k| {
            let word = *input.vertices.get(k)?;
            scenery_kind(
                input.terrain,
                input.land.word.terrain.of(word),
                input.land.word.scene.of(word),
            )
        })
        .collect();
    let obstacles: Vec<dereth_scenery::KeptClear> =
        input.obstacles.iter().map(KeptClear::layer).collect();
    let grid = input.land.grid();
    #[allow(clippy::cast_precision_loss)]
    let spacing = grid.cell_length / grid.vertices_per_cell as f32;
    #[allow(clippy::cast_sign_loss)]
    let tile = (input.block.x as u32, input.block.y as u32);
    let src = Ac2Source {
        scenes: input.scenes,
        source,
        kinds: RefCell::default(),
        made: RefCell::default(),
    };
    let tile_input = dereth_scenery::TileInput {
        tile,
        squares: n,
        spacing,
        kinds: &kinds,
        obstacles: &obstacles,
        degrade: input.degrade,
        water: input.water,
    };
    dereth_scenery::grow_tile(&tile_input, &ground, &src)
        .into_iter()
        .map(|o| SceneryObject {
            object: DataId(o.object),
            origin: ac2_v3(o.origin),
            rotation: Quat {
                w: o.rotation.w,
                x: o.rotation.x,
                y: o.rotation.y,
                z: o.rotation.z,
            },
            scale: ac2_v3(o.scale),
            frill: o.frill,
        })
        .collect()
}

/// Whether point `(x, y)` of a block is on the road: its `side` by `side` landscape `words` say
/// which vertices are, and a road reaches out from them by its width.
// D2-03618
#[must_use]
pub fn on_road(land: &LandConstants, side: usize, words: &[u32], x: f32, y: f32) -> bool {
    let step = land.grid().vertex_spacing();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (sx, sy) = (
        (x * (1.0 / step)).floor() as i64,
        (y * (1.0 / step)).floor() as i64,
    );
    let road = |i: i64, j: i64| {
        let (Ok(i), Ok(j)) = (usize::try_from(i), usize::try_from(j)) else {
            return false;
        };
        if i >= side || j >= side {
            return false;
        }
        land.word.road.of(words[i * side + j]) != 0
    };
    #[allow(clippy::cast_precision_loss)]
    let (dx, dy) = (x - sx as f32 * step, y - sy as f32 * step);
    dereth_primitives::land_grid::on_road_square(
        road(sx, sy),
        road(sx, sy + 1),
        road(sx + 1, sy),
        road(sx + 1, sy + 1),
        dx,
        dy,
        step,
        land.road_width,
    )
}
