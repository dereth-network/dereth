//! A world's scenery layer as its records hold it (`docs/formats/50-scenery-layer.md`).
//!
//! The head record holds the lattice, the kinds, the scenes, the objects drawn at uneven scales
//! and the shapes placed objects keep clear; one record per tile holds its points' kinds and its
//! water. The records lie in the portal file's material-instance range, past its one placeholder:
//! the head at [`HEAD`], tile `(tx, ty)` at [`tile_record`].

use std::collections::HashMap;
use std::sync::Arc;

use dereth_primitives::Vec3;

use crate::grow::{ClearCylinder, KeptClear, Source};
use crate::model::{Group, Member, Scene, SceneLevel, SceneryKind, WeightedScene};

/// The head record's id.
pub const HEAD: u32 = 0x18FF_FFFF;

/// The first tile record's id; tile `(tx, ty)` is this plus `tx * 0x1000 + ty`.
pub const FIRST_TILE: u32 = 0x1800_1000;

/// Tiles along each axis a layer can hold: tile coordinates are below this.
pub const MAX_TILES: u32 = 0xFFF;

/// The format's version, the head's second word.
pub const VERSION: u32 = 1;

const MAGIC: u32 = u32::from_le_bytes(*b"SCNL");

/// Tile `(tx, ty)`'s record id, when the layer can hold the tile.
#[must_use]
pub const fn tile_record(tx: u32, ty: u32) -> Option<u32> {
    if tx < MAX_TILES && ty < MAX_TILES {
        Some(FIRST_TILE + tx * 0x1000 + ty)
    } else {
        None
    }
}

/// Why a record does not read as the layer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerError {
    /// It is not a scenery layer's head.
    NotALayer,
    /// It is a version this reader does not know.
    Version(u32),
    /// It ends early, or says something no layer says.
    Malformed,
}

impl std::fmt::Display for LayerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotALayer => write!(f, "not a scenery layer"),
            Self::Version(v) => write!(f, "scenery layer version {v}, this reader knows {VERSION}"),
            Self::Malformed => write!(f, "a scenery layer record ends early or says nonsense"),
        }
    }
}

impl std::error::Error for LayerError {}

/// An object drawn by another of the world's objects when it is placed at an uneven scale: its
/// ground axes' scales over its height's, in thousandths to a twentieth ([`aspect`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Variant {
    pub object: u32,
    pub aspect: [i32; 2],
}

/// A scale's two ground axes over its height, in thousandths, to a twentieth; the same along an
/// axis within a thousandth reads as even (1000).
#[must_use]
pub fn aspect(s: Vec3) -> [i32; 2] {
    let q = |v: f32| {
        let r = f64::from(v) / f64::from(s.z);
        if (r - 1.0).abs() < 1e-3 {
            1000
        } else {
            // LINT-OK: a ratio of a few at most, in thousandths
            #[allow(clippy::cast_possible_truncation)]
            let k = ((r * 20.0).round() * 50.0) as i32;
            k
        }
    };
    [q(s.x), q(s.y)]
}

/// The shapes a placed object keeps clear, in its own frame, by object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clearance {
    pub boxes: Vec<(Vec3, Vec3)>,
    pub cylinders: Vec<ClearCylinder>,
}

/// A layer's head: its lattice, kinds, scenes, variants and clearances.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    /// The lattice's spacing, meters, and its first point in world meters.
    pub spacing: f32,
    pub origin: [f32; 2],
    /// Lattice squares along a tile's side.
    pub squares: u32,
    /// The kinds, each by its name: a point's kind `k` (1 and up) is `kinds[k - 1]`.
    pub kinds: Vec<(String, SceneryKind)>,
    pub scenes: Vec<(u32, Scene)>,
    pub variants: Vec<(Variant, u32)>,
    pub clearances: Vec<(u32, Clearance)>,
}

/// One tile's own record: its water and its points' kinds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    /// The height of the tile's water surface, if it has water.
    pub water: Option<f32>,
    /// Each of its `squares²` points' kind (0 for none), x major; the points on its east and north
    /// edges are the next tiles'.
    pub kinds: Vec<u8>,
}

struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn b(&mut self, v: bool) {
        self.u8(u8::from(v));
    }
    fn len(&mut self, n: usize) {
        self.u32(u32::try_from(n).unwrap_or(u32::MAX));
    }
    fn v3(&mut self, v: Vec3) {
        self.f32(v.x);
        self.f32(v.y);
        self.f32(v.z);
    }
    fn text(&mut self, s: &str) {
        self.len(s.len());
        self.0.extend_from_slice(s.as_bytes());
    }
}

struct In<'a>(&'a [u8]);

type R<T> = Result<T, LayerError>;

impl In<'_> {
    fn take(&mut self, n: usize) -> R<&[u8]> {
        if self.0.len() < n {
            return Err(LayerError::Malformed);
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> R<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32(&mut self) -> R<i32> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn f32(&mut self) -> R<f32> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn b(&mut self) -> R<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(LayerError::Malformed),
        }
    }
    /// A count, at most what the bytes left could hold at `each` bytes apiece.
    fn len(&mut self, each: usize) -> R<usize> {
        let n = usize::try_from(self.u32()?).map_err(|_| LayerError::Malformed)?;
        if n.saturating_mul(each) > self.0.len() {
            return Err(LayerError::Malformed);
        }
        Ok(n)
    }
    fn v3(&mut self) -> R<Vec3> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }
    fn text(&mut self) -> R<String> {
        let n = self.len(1)?;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| LayerError::Malformed)
    }
}

/// A member's tag.
const OBJECT: u8 = 1;
const GROUP: u8 = 2;
const SCENE: u8 = 3;

/// How deep groups and scenes may nest in a record.
const MOST_DEPTH: u32 = 32;

fn put_members(o: &mut Out, members: &[Member]) {
    o.len(members.len());
    for m in members {
        match m {
            Member::Object(id) => {
                o.u8(OBJECT);
                o.u32(*id);
            }
            Member::Scene(id) => {
                o.u8(SCENE);
                o.u32(*id);
            }
            Member::Group(g) => {
                o.u8(GROUP);
                put_group(o, g);
            }
        }
    }
}

fn get_members(r: &mut In<'_>, depth: u32) -> R<Vec<Member>> {
    if depth > MOST_DEPTH {
        return Err(LayerError::Malformed);
    }
    let n = r.len(5)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(match r.u8()? {
            OBJECT => Member::Object(r.u32()?),
            SCENE => Member::Scene(r.u32()?),
            GROUP => Member::Group(Box::new(get_group(r, depth + 1)?)),
            _ => return Err(LayerError::Malformed),
        });
    }
    Ok(out)
}

fn put_group(o: &mut Out, g: &Group) {
    o.v3(g.min_location);
    o.v3(g.max_location);
    for v in [g.min_rotation, g.max_rotation, g.frequency] {
        o.f32(v);
    }
    o.v3(g.min_scale);
    o.v3(g.max_scale);
    for v in [
        g.scale_depth,
        g.min_slope,
        g.max_slope,
        g.min_above_dry_land,
        g.max_above_dry_land,
        g.min_above_water,
        g.max_above_water,
        g.min_below_water,
        g.max_below_water,
        g.min_water_depth,
        g.max_water_depth,
        g.min_below_ground,
        g.max_below_ground,
        g.clearance_radius,
        g.check_slope_radius,
        g.min_slope_in_radius,
        g.max_slope_in_radius,
        g.align_max_heading_offset,
    ] {
        o.f32(v);
    }
    for v in [
        g.align,
        g.orient,
        g.scale_check_radius,
        g.scale_subobject_locations,
        g.scale_subobject_sizes,
        g.rotate_subobjects_for_location,
        g.rotate_subobjects_for_orientation,
        g.scale_clearance,
        g.skip_position_check,
        g.radius_in_3d,
    ] {
        o.b(v);
    }
    for v in [
        g.max_objects,
        g.height_relative,
        g.scale_type,
        g.above_dry_land_type,
        g.above_water_type,
        g.below_water_type,
        g.water_depth_type,
        g.below_ground_type,
    ] {
        o.u32(v);
    }
    put_members(o, &g.members);
}

fn get_group(r: &mut In<'_>, depth: u32) -> R<Group> {
    let mut g = Group {
        min_location: r.v3()?,
        max_location: r.v3()?,
        min_rotation: r.f32()?,
        max_rotation: r.f32()?,
        frequency: r.f32()?,
        min_scale: r.v3()?,
        max_scale: r.v3()?,
        ..Group::default()
    };
    for v in [
        &mut g.scale_depth,
        &mut g.min_slope,
        &mut g.max_slope,
        &mut g.min_above_dry_land,
        &mut g.max_above_dry_land,
        &mut g.min_above_water,
        &mut g.max_above_water,
        &mut g.min_below_water,
        &mut g.max_below_water,
        &mut g.min_water_depth,
        &mut g.max_water_depth,
        &mut g.min_below_ground,
        &mut g.max_below_ground,
        &mut g.clearance_radius,
        &mut g.check_slope_radius,
        &mut g.min_slope_in_radius,
        &mut g.max_slope_in_radius,
        &mut g.align_max_heading_offset,
    ] {
        *v = r.f32()?;
    }
    for v in [
        &mut g.align,
        &mut g.orient,
        &mut g.scale_check_radius,
        &mut g.scale_subobject_locations,
        &mut g.scale_subobject_sizes,
        &mut g.rotate_subobjects_for_location,
        &mut g.rotate_subobjects_for_orientation,
        &mut g.scale_clearance,
        &mut g.skip_position_check,
        &mut g.radius_in_3d,
    ] {
        *v = r.b()?;
    }
    for v in [
        &mut g.max_objects,
        &mut g.height_relative,
        &mut g.scale_type,
        &mut g.above_dry_land_type,
        &mut g.above_water_type,
        &mut g.below_water_type,
        &mut g.water_depth_type,
        &mut g.below_ground_type,
    ] {
        *v = r.u32()?;
    }
    g.members = get_members(r, depth)?;
    Ok(g)
}

impl Head {
    /// The head record's bytes.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::new());
        o.u32(MAGIC);
        o.u32(VERSION);
        o.f32(self.spacing);
        o.f32(self.origin[0]);
        o.f32(self.origin[1]);
        o.u32(self.squares);
        o.len(self.kinds.len());
        for (name, k) in &self.kinds {
            o.text(name);
            o.len(k.scenes.len());
            for s in &k.scenes {
                o.u32(s.scene);
                o.f32(s.frequency);
            }
        }
        o.len(self.scenes.len());
        for (id, s) in &self.scenes {
            o.u32(*id);
            o.len(s.levels.len());
            for l in &s.levels {
                o.f32(l.min_distance);
                o.f32(l.ideal_distance);
                o.f32(l.max_distance);
                put_members(&mut o, &l.members);
            }
            o.b(s.decoration.is_some());
            if let Some(g) = &s.decoration {
                put_group(&mut o, g);
            }
        }
        o.len(self.variants.len());
        for (v, id) in &self.variants {
            o.u32(v.object);
            o.i32(v.aspect[0]);
            o.i32(v.aspect[1]);
            o.u32(*id);
        }
        o.len(self.clearances.len());
        for (id, c) in &self.clearances {
            o.u32(*id);
            o.len(c.boxes.len());
            for (a, b) in &c.boxes {
                o.v3(*a);
                o.v3(*b);
            }
            o.len(c.cylinders.len());
            for c in &c.cylinders {
                o.v3(c.low);
                o.f32(c.height);
                o.f32(c.radius);
            }
        }
        o.0
    }

    /// The head a record holds.
    ///
    /// # Errors
    /// The record is not a layer's head, is of another version, or is malformed.
    pub fn decode(bytes: &[u8]) -> Result<Self, LayerError> {
        let mut r = In(bytes);
        if r.u32().map_err(|_| LayerError::NotALayer)? != MAGIC {
            return Err(LayerError::NotALayer);
        }
        let version = r.u32()?;
        if version != VERSION {
            return Err(LayerError::Version(version));
        }
        let spacing = r.f32()?;
        let origin = [r.f32()?, r.f32()?];
        let squares = r.u32()?;
        if spacing.is_nan() || spacing <= 0.0 || squares == 0 || squares > 255 {
            return Err(LayerError::Malformed);
        }
        let n = r.len(8)?;
        let mut kinds = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.text()?;
            let m = r.len(8)?;
            let mut scenes = Vec::with_capacity(m);
            for _ in 0..m {
                scenes.push(WeightedScene {
                    scene: r.u32()?,
                    frequency: r.f32()?,
                });
            }
            kinds.push((name, SceneryKind { scenes }));
        }
        let n = r.len(9)?;
        let mut scenes = Vec::with_capacity(n);
        for _ in 0..n {
            let id = r.u32()?;
            let m = r.len(16)?;
            let mut levels = Vec::with_capacity(m);
            for _ in 0..m {
                levels.push(SceneLevel {
                    min_distance: r.f32()?,
                    ideal_distance: r.f32()?,
                    max_distance: r.f32()?,
                    members: get_members(&mut r, 0)?,
                });
            }
            let decoration = if r.b()? {
                Some(get_group(&mut r, 0)?)
            } else {
                None
            };
            scenes.push((id, Scene { levels, decoration }));
        }
        let n = r.len(16)?;
        let mut variants = Vec::with_capacity(n);
        for _ in 0..n {
            let object = r.u32()?;
            let aspect = [r.i32()?, r.i32()?];
            variants.push((Variant { object, aspect }, r.u32()?));
        }
        let n = r.len(12)?;
        let mut clearances = Vec::with_capacity(n);
        for _ in 0..n {
            let id = r.u32()?;
            let m = r.len(24)?;
            let mut boxes = Vec::with_capacity(m);
            for _ in 0..m {
                boxes.push((r.v3()?, r.v3()?));
            }
            let m = r.len(20)?;
            let mut cylinders = Vec::with_capacity(m);
            for _ in 0..m {
                cylinders.push(ClearCylinder {
                    low: r.v3()?,
                    height: r.f32()?,
                    radius: r.f32()?,
                });
            }
            clearances.push((id, Clearance { boxes, cylinders }));
        }
        if !r.0.is_empty() {
            return Err(LayerError::Malformed);
        }
        Ok(Self {
            spacing,
            origin,
            squares,
            kinds,
            scenes,
            variants,
            clearances,
        })
    }
}

impl Tile {
    /// The tile record's bytes: its water, then its kinds in runs of one kind.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::new());
        o.b(self.water.is_some());
        o.f32(self.water.unwrap_or(0.0));
        let mut k = 0;
        while k < self.kinds.len() {
            let v = self.kinds[k];
            let mut run = 1;
            while run < 255 && k + run < self.kinds.len() && self.kinds[k + run] == v {
                run += 1;
            }
            #[allow(clippy::cast_possible_truncation)]
            o.u8(run as u8);
            o.u8(v);
            k += run;
        }
        o.0
    }

    /// The tile a record holds, for a layer of `squares` squares a tile side.
    ///
    /// # Errors
    /// The record is malformed: its runs do not cover the tile's points exactly.
    pub fn decode(bytes: &[u8], squares: u32) -> Result<Self, LayerError> {
        let mut r = In(bytes);
        let has_water = r.b()?;
        let water = r.f32()?;
        let n = usize::try_from(squares * squares).map_err(|_| LayerError::Malformed)?;
        let mut kinds = Vec::with_capacity(n);
        while !r.0.is_empty() {
            let run = usize::from(r.u8()?);
            let v = r.u8()?;
            if run == 0 || kinds.len() + run > n {
                return Err(LayerError::Malformed);
            }
            kinds.extend(std::iter::repeat_n(v, run));
        }
        if kinds.len() != n {
            return Err(LayerError::Malformed);
        }
        Ok(Self {
            water: has_water.then_some(water),
            kinds,
        })
    }
}

/// A layer read from its head, ready to grow: its kinds and scenes as the generator asks for them.
#[derive(Debug)]
pub struct Layer {
    pub head: Head,
    kinds: Vec<Arc<SceneryKind>>,
    scenes: HashMap<u32, Arc<Scene>>,
    variants: HashMap<Variant, u32>,
    clearances: HashMap<u32, Clearance>,
}

impl Layer {
    /// The layer its head record holds.
    ///
    /// # Errors
    /// As [`Head::decode`].
    pub fn new(head_record: &[u8]) -> Result<Self, LayerError> {
        Ok(Self::from_head(Head::decode(head_record)?))
    }

    #[must_use]
    pub fn from_head(head: Head) -> Self {
        Self {
            kinds: head
                .kinds
                .iter()
                .map(|(_, k)| Arc::new(k.clone()))
                .collect(),
            scenes: head
                .scenes
                .iter()
                .map(|(id, s)| (*id, Arc::new(s.clone())))
                .collect(),
            variants: head.variants.iter().copied().collect(),
            clearances: head.clearances.iter().cloned().collect(),
            head,
        }
    }

    /// The tile side, meters.
    #[must_use]
    pub fn tile_length(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let n = self.head.squares as f32;
        n * self.head.spacing
    }

    /// The object that draws `object` at `scale`: its variant at an uneven scale when the layer
    /// has one, else itself (drawn at the scale's height).
    #[must_use]
    pub fn drawn(&self, object: u32, scale: Vec3) -> u32 {
        let aspect = aspect(scale);
        if aspect == [1000, 1000] {
            return object;
        }
        self.variants
            .get(&Variant { object, aspect })
            .copied()
            .unwrap_or(object)
    }

    /// What a placed object standing at `origin`, turned by `rotation`, keeps clear: the shapes
    /// the layer gives its object, else its spot.
    #[must_use]
    pub fn kept_clear(
        &self,
        object: u32,
        origin: Vec3,
        rotation: dereth_primitives::Quat,
    ) -> KeptClear {
        let c = self.clearances.get(&object);
        KeptClear {
            origin,
            rotation,
            boxes: c.map(|c| c.boxes.clone()).unwrap_or_default(),
            cylinders: c.map(|c| c.cylinders.clone()).unwrap_or_default(),
        }
    }

    /// Tile `(tx, ty)`'s `(squares + 1)²` points' kinds, x major, its east and north edges read
    /// from the next tiles (none where a tile is missing), as [`crate::TileInput::kinds`] takes
    /// them; with its water. `tile` reads a tile's record.
    #[must_use]
    pub fn tile_kinds(
        &self,
        tx: u32,
        ty: u32,
        tile: &dyn Fn(u32, u32) -> Option<Tile>,
    ) -> (Vec<Option<u32>>, Option<f32>) {
        let n = self.head.squares as usize;
        let side = n + 1;
        let own = tile(tx, ty);
        let east = tile(tx + 1, ty);
        let north = tile(tx, ty + 1);
        let corner = tile(tx + 1, ty + 1);
        let at = |t: &Option<Tile>, i: usize, j: usize| {
            t.as_ref()
                .and_then(|t| t.kinds.get(i * n + j))
                .copied()
                .filter(|&k| k != 0)
                .map(u32::from)
        };
        let mut kinds = Vec::with_capacity(side * side);
        for i in 0..side {
            for j in 0..side {
                kinds.push(match (i == n, j == n) {
                    (false, false) => at(&own, i, j),
                    (true, false) => at(&east, 0, j),
                    (false, true) => at(&north, i, 0),
                    (true, true) => at(&corner, 0, 0),
                });
            }
        }
        (kinds, own.and_then(|t| t.water))
    }
}

impl Source for Layer {
    fn kind(&self, id: u32) -> Option<Arc<SceneryKind>> {
        let k = usize::try_from(id).ok()?.checked_sub(1)?;
        self.kinds.get(k).cloned()
    }

    fn scene(&self, id: u32) -> Option<Arc<Scene>> {
        self.scenes.get(&id).cloned()
    }
}
