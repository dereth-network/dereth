//! A model as the view holds it: its triangles, each in one flat color and some with holes, and a
//! sphere around them.
//!
//! A setup is one mesh: its parts at the pose they rest in, at the setup's own sizes. A thing of
//! the world is then one mesh at one place, whatever it is made of.

use std::collections::{HashMap, HashSet};
use std::hash::Hasher as _;
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use dereth_assets::common::{Polygon, VertexArray};
use dereth_assets::{Environment, GfxObj, GfxObjDegradeInfo, Setup};
use dereth_dat::{divine_type, DbType};
use dereth_primitives::frame::{l2g, localtoglobal, localtoglobalvec, V3};
use dereth_primitives::{half, DataId, Frame, Vec3};

use crate::color::{Color, Colors, Mask};
use crate::files::{held, portal, v3, Changed, Files};

/// The pose an object rests in, and the one a setup without it falls back to.
const RESTING: u32 = 0x65;
const DEFAULT: u32 = 0;

/// Less solid than this, a face isn't drawn: the level designers' markers and the panes that
/// only sort what is behind them.
const FAINT: u8 = 26;
/// From this solid on, a face hides what is behind it.
const SOLID: u8 = 230;

/// A corner of a mesh, in the model's own meters, which way its surface looks there, and the
/// place there in the picture that covers it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Corner {
    pub at: [f32; 3],
    /// The direction as three signed bytes.
    pub normal: u32,
    /// The place as two half floats, right and down.
    pub spot: u32,
}

/// A triangle.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct Face {
    /// Its corners' places in the mesh, counterclockwise seen from the side it shows.
    pub corners: [u32; 3],
    /// Its color, red lowest, and how solid it is highest.
    pub color: u32,
    /// Its mask's place among the mesh's, from 1, and [`REPEATED`]; 0 when it has no holes.
    pub mask: u32,
}

/// The bit of a face's mask that says its picture lies on it more than once.
const REPEATED: u32 = 1 << 31;

impl Face {
    /// The same face where its corners are `base` places further on, and each mask is where
    /// `masks` says.
    pub fn moved(self, base: u32, masks: &[u32]) -> Self {
        let mask = masks[(self.mask & !REPEATED) as usize] | self.mask & REPEATED;
        Self {
            corners: self.corners.map(|c| c + base),
            mask,
            ..self
        }
    }
}

/// A model, ready to be kept on the card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub corners: Vec<Corner>,
    pub faces: Vec<Face>,
    pub masks: Vec<Arc<Mask>>,
    /// How many of its faces, the first ones, hide what is behind them.
    pub solid: usize,
    /// The middle of the box around it, and how far its farthest corner is from there.
    pub center: Vec3,
    pub radius: f32,
    /// The color of the whole, seen from too far away to see its faces.
    pub tone: Color,
    /// A number that two different meshes don't share.
    pub print: u64,
}

impl Mesh {
    /// Its faces in order, its sphere and its tone, once its faces are in.
    fn finish(mut self) -> Self {
        let clear = |f: &Face| f.mask != 0 || f.color.to_le_bytes()[3] < SOLID;
        self.faces.sort_by_key(clear);
        self.solid = self.faces.partition_point(|f| !clear(f));
        let at = |c: &Corner| glam::Vec3::from(c.at);
        let mut lo = glam::Vec3::INFINITY;
        let mut hi = glam::Vec3::NEG_INFINITY;
        for c in &self.corners {
            lo = lo.min(at(c));
            hi = hi.max(at(c));
        }
        if self.corners.is_empty() {
            return self;
        }
        let center = (lo + hi) * 0.5;
        self.radius = self
            .corners
            .iter()
            .map(|c| at(c).distance(center))
            .fold(0.0, f32::max);
        self.center = Vec3::new(center.x, center.y, center.z);
        // Each face counts for its size.
        let mut sum = glam::Vec4::ZERO;
        for f in &self.faces {
            let [a, b, c] = f.corners.map(|i| at(&self.corners[i as usize]));
            let size = (b - a).cross(c - a).length();
            let [r, g, b, _] = f.color.to_le_bytes().map(f32::from);
            sum += glam::Vec4::new(r, g, b, 1.0) * size;
        }
        let mean = sum / sum.w.max(f32::MIN_POSITIVE);
        // LINT-OK: averages of bytes.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        self.tone = [byte(mean.x), byte(mean.y), byte(mean.z), 255];
        let mut print = std::hash::DefaultHasher::new();
        print.write(bytemuck::cast_slice(&self.corners));
        print.write(bytemuck::cast_slice(&self.faces));
        for mask in &self.masks {
            print.write(bytemuck::bytes_of(&**mask));
        }
        self.print = print.finish();
        self
    }

    /// The place of `mask` among the mesh's, from 1.
    fn mask(&mut self, mask: &Arc<Mask>) -> u32 {
        let known = self.masks.iter().position(|m| Arc::ptr_eq(m, mask));
        let at = known.unwrap_or_else(|| {
            self.masks.push(Arc::clone(mask));
            self.masks.len() - 1
        });
        // LINT-OK: a model has a few pictures.
        #[allow(clippy::cast_possible_truncation)]
        let at = at as u32 + 1;
        at
    }

    /// Put in `other`'s faces, `scale` times as large and stood at `frame`.
    fn add(&mut self, other: &Self, frame: &Frame, scale: Vec3) {
        let turned = l2g(frame.rotation);
        // Stretched an odd number of times below zero, a face is seen from its other side.
        let mirrored = scale.x * scale.y * scale.z < 0.0;
        // LINT-OK: a model has a few thousand corners.
        #[allow(clippy::cast_possible_truncation)]
        let base = self.corners.len() as u32;
        self.corners.extend(other.corners.iter().map(|c| {
            let p = localtoglobal(frame, times(Vec3::new(c.at[0], c.at[1], c.at[2]), scale));
            Corner {
                at: [p.x, p.y, p.z],
                normal: pack(localtoglobalvec(turned, over(unpack(c.normal), scale))),
                spot: c.spot,
            }
        }));
        let masks: Vec<u32> = std::iter::once(0)
            .chain(other.masks.iter().map(|m| self.mask(m)))
            .collect();
        self.faces.extend(other.faces.iter().map(|f| {
            let mut f = f.moved(base, &masks);
            if mirrored {
                f.corners.swap(1, 2);
            }
            f
        }));
    }
}

/// A direction as three signed bytes.
pub fn pack(v: Vec3) -> u32 {
    let n = v3(v).normalize_or(glam::Vec3::Z) * 127.0;
    // LINT-OK: -127 to 127.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let b = |v: f32| (v.round() as i8) as u8;
    u32::from_le_bytes([b(n.x), b(n.y), b(n.z), 0])
}

/// The direction [`pack`] packed.
pub fn unpack(n: u32) -> Vec3 {
    let [x, y, z, _] = n.to_le_bytes().map(|b| f32::from(b.cast_signed()) / 127.0);
    Vec3::new(x, y, z)
}

/// Two numbers of no great size as the nearest half floats.
fn halves(a: f32, b: f32) -> u32 {
    let half = |v: f32| {
        // A half float has 13 bits of fraction fewer, and none this small.
        let v = v.clamp(-1000.0, 1000.0);
        let near = f32::from_bits((v.to_bits() + 0x1000) & !0x1FFF);
        half::bits(if v.abs() < 1e-4 { 0.0 } else { near })
    };
    u32::from(half(a)) | u32::from(half(b)) << 16
}

/// What a room is built from: a shape of an environment, and the surfaces its walls take.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RoomShape {
    pub environment: DataId,
    pub structure: u16,
    pub surfaces: Box<[DataId]>,
}

/// The models of a set of files, each part and color read once however many models use it. Used
/// from many threads at once.
pub struct Models {
    files: Arc<dyn Files>,
    colors: Colors,
    parts: Mutex<HashMap<DataId, Option<Arc<Part>>>>,
    environments: Mutex<HashMap<DataId, Option<Arc<Environment>>>>,
}

/// A part as it is drawn up close, with the records its shape is read from beside its own.
struct Part {
    mesh: Mesh,
    from: Vec<DataId>,
}

impl Models {
    pub fn new(files: Arc<dyn Files>) -> Self {
        Self {
            files,
            colors: Colors::default(),
            parts: Mutex::default(),
            environments: Mutex::default(),
        }
    }

    /// Those of `files`, which have nothing but `changed` otherwise, with all that was read of
    /// these and is the same; nothing when a color that was read may be another.
    pub fn after(&self, files: Arc<dyn Files>, changed: &Changed) -> Option<Self> {
        let colors = self.colors.after(changed)?;
        let mut parts = held(&self.parts).clone();
        parts.retain(|id, part| {
            let from = part.iter().flat_map(|p| &p.from);
            !changed.portal(*id) && !from.copied().any(|id| changed.portal(id))
        });
        let mut environments = held(&self.environments).clone();
        environments.retain(|id, _| !changed.portal(*id));
        Some(Self {
            files,
            colors,
            parts: Mutex::new(parts),
            environments: Mutex::new(environments),
        })
    }

    pub fn files(&self) -> &dyn Files {
        &*self.files
    }

    pub const fn colors(&self) -> &Colors {
        &self.colors
    }

    /// The model `id`: a setup's parts together, or a part alone. Nothing when the files have
    /// none; a mesh without faces when the game draws nothing for it. The records its shape is
    /// read from are put into `from`, there or not.
    pub fn model(&self, id: DataId, from: &mut Vec<DataId>) -> Option<Mesh> {
        from.push(id);
        match divine_type(id)? {
            DbType::GfxObj => {
                let part = self.part(id)?;
                from.extend(&part.from);
                Some(part.mesh.clone().finish())
            }
            DbType::Setup => {
                let setup: Setup = portal(&*self.files, id)?;
                let mut out = Mesh::default();
                for (id, frame, scale) in posed(&setup) {
                    from.push(id);
                    if let Some(part) = self.part(id) {
                        from.extend(&part.from);
                        out.add(&part.mesh, &frame, scale);
                    }
                }
                Some(out.finish())
            }
            _ => None,
        }
    }

    /// A room's walls, floor and ceiling, in its own meters. Its doorways are open: the faces
    /// that only stand for the way through are left out, and those with a picture (a grate, a
    /// curtain) stay.
    pub fn room(&self, shape: &RoomShape, from: &mut Vec<DataId>) -> Option<Mesh> {
        from.push(shape.environment);
        let environment = kept(&self.environments, shape.environment, || {
            portal(&*self.files, shape.environment)
        })?;
        let cell = environment
            .cells
            .iter()
            .find(|c| c.cellstruct_id == u32::from(shape.structure))?;
        let ways = cell.portals.iter().copied().map(usize::from).collect();
        let walls = self.walls(&cell.polygons, &ways, &shape.surfaces);
        Some(
            self.faces(&cell.vertex_array, walls, &shape.surfaces)
                .finish(),
        )
    }

    /// Those of `polygons` that are drawn when the ones at `ways` stand for a way through: all
    /// but these, and of these the ones with a picture.
    fn walls<'a>(
        &'a self,
        polygons: &'a [Polygon],
        ways: &'a HashSet<usize>,
        surfaces: &'a [DataId],
    ) -> impl Iterator<Item = &'a Polygon> + Clone + 'a {
        let open = move |(i, p): &(usize, &Polygon)| {
            ways.contains(i)
                && surfaces
                    .get(usize::from(p.pos_surface))
                    .is_none_or(|&s| !self.colors.surface(&*self.files, s).pictured)
        };
        let walls = polygons.iter().enumerate().filter(move |p| !open(p));
        walls.map(|(_, p)| p)
    }

    /// The part `id` as it is drawn up close.
    fn part(&self, id: DataId) -> Option<Arc<Part>> {
        kept(&self.parts, id, || {
            let own: GfxObj = portal(&*self.files, id)?;
            let near = self.near(&own);
            let from = own.did_degrade.into_iter().chain([near]).collect();
            let drawn = match near {
                _ if near == id => Some(own),
                // The number zero is never drawn.
                DataId(0) => None,
                _ => portal(&*self.files, near),
            };
            let mesh = drawn.map_or_else(Mesh::default, |d| {
                // A building's doorways are open, as its rooms' are.
                let nodes = d.drawing_bsp.iter().flat_map(|t| &t.nodes);
                let ways = nodes.flat_map(|n| &n.in_portals);
                let ways = ways.filter_map(|w| usize::try_from(w.0).ok()).collect();
                let walls = self.walls(&d.polygons, &ways, &d.surfaces);
                self.faces(&d.vertex_array, walls, &d.surfaces)
            });
            Some(Part { mesh, from })
        })
    }

    /// Which part is drawn for `g` up close: its first level of detail that is meant for some
    /// distance, else its last.
    fn near(&self, g: &GfxObj) -> DataId {
        let levels: Option<GfxObjDegradeInfo> = g.did_degrade.and_then(|d| portal(&*self.files, d));
        levels
            .iter()
            .flat_map(|l| &l.degrades)
            .find(|l| l.ideal_dist > 0.0)
            .or(levels.as_ref().and_then(|l| l.degrades.last()))
            .map_or(g.id, |l| l.gfxobj_id)
    }

    /// The faces `polygons` draw: each side that shows, in its surface's color.
    fn faces<'a>(
        &self,
        points: &VertexArray,
        polygons: impl IntoIterator<Item = &'a Polygon> + Clone,
        surfaces: &[DataId],
    ) -> Mesh {
        // The game draws what a model has on one surface together: when one of its polygons
        // shows from both sides, so do they all.
        let all = polygons.clone().into_iter();
        let both: HashSet<u16> = all
            .filter(|p| p.sides_type == 1)
            .map(|p| p.pos_surface)
            .collect();
        let mut out = Mesh::default();
        let mut placed: HashMap<(usize, bool, u32), u32> = HashMap::new();
        for p in polygons {
            let mut side = |surface: u16, spots: &Option<Vec<u8>>, back: bool| {
                let Some(&surface) = surfaces.get(usize::from(surface)) else {
                    return;
                };
                let coat = self.colors.surface(&*self.files, surface);
                if coat.color[3] < FAINT {
                    return;
                }
                let color = u32::from_le_bytes(coat.color);
                let mut mask = coat.mask.as_ref().map_or(0, |m| out.mask(m));
                let mut repeated = false;
                let corners: Vec<u32> = p
                    .vertex_ids
                    .iter()
                    .enumerate()
                    .filter_map(|(k, &i)| {
                        let at = corner_of(points, i)?;
                        let v = &points.vertices[at];
                        // Only a face with holes needs to know where its picture lies: at the
                        // vertex's first place there when the face names none.
                        let place = match spots {
                            _ if mask == 0 => None,
                            Some(s) => s.get(k).and_then(|&i| v.uvs.get(usize::from(i))),
                            None => v.uvs.first(),
                        };
                        let spot = place.map_or(0, |&(u, v)| {
                            let once = -0.02..=1.02;
                            repeated |= !once.contains(&u) || !once.contains(&v);
                            halves(u, v)
                        });
                        Some(*placed.entry((at, back, spot)).or_insert_with(|| {
                            let n = if back { v.normal.mul(-1.0) } else { v.normal };
                            out.corners.push(Corner {
                                at: [v.position.x, v.position.y, v.position.z],
                                normal: pack(n),
                                spot,
                            });
                            // LINT-OK: a part has a few thousand corners.
                            #[allow(clippy::cast_possible_truncation)]
                            let i = out.corners.len() as u32 - 1;
                            i
                        }))
                    })
                    .collect();
                if repeated {
                    mask |= REPEATED;
                }
                for k in 1..corners.len().saturating_sub(1) {
                    let (a, b, c) = (corners[0], corners[k], corners[k + 1]);
                    out.faces.push(Face {
                        corners: if back { [a, c, b] } else { [a, b, c] },
                        color,
                        mask,
                    });
                }
            };
            side(p.pos_surface, &p.pos_uv_indices, false);
            if both.contains(&p.pos_surface) {
                side(p.pos_surface, &p.pos_uv_indices, true);
            } else if p.sides_type == 2 {
                side(p.neg_surface, &p.neg_uv_indices, true);
            }
        }
        out
    }
}

/// What `m` keeps for `id`, made by `make` the first time it is asked for.
fn kept<T>(
    m: &Mutex<HashMap<DataId, Option<Arc<T>>>>,
    id: DataId,
    make: impl FnOnce() -> Option<T>,
) -> Option<Arc<T>> {
    if let Some(known) = held(m).get(&id) {
        return known.clone();
    }
    // Read outside the lock: two threads may both read it, and the first one's is kept.
    let made = make().map(Arc::new);
    held(m).entry(id).or_insert(made).clone()
}

/// The place of the vertex a polygon calls `i`: the one with that number, else the one at that
/// place.
pub fn corner_of(points: &VertexArray, i: u16) -> Option<usize> {
    let v = &points.vertices;
    let at = usize::from(i);
    let named = |v: &dereth_assets::common::SwVertex| u16::try_from(v.id) == Ok(i);
    if v.get(at).is_some_and(named) {
        return Some(at);
    }
    v.iter()
        .position(named)
        .or_else(|| (at < v.len()).then_some(at))
}

/// A setup's parts at rest, each with its place and its size.
pub fn posed(setup: &Setup) -> impl Iterator<Item = (DataId, Frame, Vec3)> + '_ {
    let frames = setup
        .placement_frames
        .get(&RESTING)
        .or_else(|| setup.placement_frames.get(&DEFAULT));
    setup.parts.iter().enumerate().map(move |(i, &part)| {
        let frame = frames
            .and_then(|p| p.frames.get(i).copied())
            .unwrap_or_default();
        let scale = setup
            .default_scale
            .as_ref()
            .and_then(|s| s.get(i).copied())
            .unwrap_or(Vec3::new(1.0, 1.0, 1.0));
        (part, frame, scale)
    })
}

fn times(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// A normal of a surface stretched by `b`.
fn over(n: Vec3, b: Vec3) -> Vec3 {
    let part = |n: f32, b: f32| if b.abs() > 1e-6 { n / b } else { n };
    Vec3::new(part(n.x, b.x), part(n.y, b.y), part(n.z, b.z))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;
    use dereth_assets::common::{BspNode, BspTree, Plane};

    use crate::toy::{Toy, BOX, HOLED, HOUSE, PANE, TOWER};

    fn models() -> Models {
        Models::new(Toy::village().shared())
    }

    fn model(id: DataId) -> Option<Mesh> {
        models().model(id, &mut Vec::new())
    }

    /// The area of the faces of `mesh` that look the way `toward` says, and that they are wound
    /// as their corners' normals say.
    fn facing(mesh: &Mesh, toward: [f32; 3]) -> f32 {
        let mut area = 0.0;
        for f in &mesh.faces {
            let [a, b, c] = f.corners.map(|c| mesh.corners[c as usize]);
            let at = |c: Corner| glam::Vec3::from(c.at);
            let across = (at(b) - at(a)).cross(at(c) - at(a));
            let normal = v3(unpack(a.normal));
            assert!(across.normalize().dot(normal) > 0.99, "{f:?}");
            if across.normalize().dot(toward.into()) > 0.99 {
                area += across.length() * 0.5;
            }
        }
        area
    }

    #[test]
    fn a_box_has_the_colors_of_its_surfaces() {
        let mesh = model(BOX).expect("a box");
        assert_eq!((mesh.faces.len(), mesh.solid), (12, 12));
        assert_eq!(facing(&mesh, [0.0, 0.0, 1.0]), 4.0);
        let greens = mesh.faces.iter().filter(|f| {
            let [r, g, b, solid] = f.color.to_le_bytes();
            assert_eq!(solid, 255);
            g > r && g > b
        });
        assert_eq!(greens.count(), 2, "its top");
        // Five parts of six are red.
        assert!(mesh.tone[0] > mesh.tone[1]);
        assert_eq!(model(HOUSE).expect("a house").faces.len(), 10);
    }

    #[test]
    fn a_house_s_doorways_are_open_but_for_what_hangs_in_them() {
        let leaf = BspNode {
            tag: u32::from_be_bytes(*b"LEAF"),
            ..BspNode::default()
        };
        let door = BspNode {
            tag: u32::from_be_bytes(*b"PORT"),
            plane: Some(Plane::default()),
            pos_child: Some(1),
            neg_child: Some(2),
            in_portals: vec![(1, 0)],
            ..BspNode::default()
        };
        let faces = |hung: Option<DataId>| {
            let mut toy = Toy::village();
            let mut house: GfxObj = portal(&toy, HOUSE).expect("a house");
            house.drawing_bsp = Some(BspTree {
                nodes: vec![door.clone(), leaf.clone(), leaf.clone()],
            });
            if let Some(hung) = hung {
                house.polygons[1].pos_surface = 2;
                house.surfaces.push(hung);
            }
            toy.put_portal(HOUSE, house.encode());
            let models = Models::new(toy.shared());
            let mesh = models.model(HOUSE, &mut Vec::new());
            mesh.expect("a house").faces.len()
        };
        assert_eq!(faces(None), 8);
        assert_eq!(faces(Some(HOLED)), 10);
    }

    #[test]
    fn a_setup_is_its_parts_at_the_pose_they_rest_in() {
        let mesh = model(TOWER).expect("a tower");
        assert_eq!(mesh.faces.len(), 24);
        // The tops of both boxes, and of the upper one a quarter.
        assert_eq!(facing(&mesh, [0.0, 0.0, 1.0]), 5.0);
        let high = mesh.corners.iter().map(|c| c.at[2]).fold(0.0, f32::max);
        assert_eq!(high, 3.0);
    }

    #[test]
    fn a_part_mirrored_still_shows_its_outside() {
        let part = model(BOX).expect("a box");
        for scale in [[-1.0, 1.0, 1.0], [2.0, -1.0, 1.0], [-1.0, -1.0, 1.0]] {
            let mut mesh = Mesh::default();
            let [x, y, z] = scale;
            mesh.add(&part, &Frame::default(), Vec3::new(x, y, z));
            assert_eq!(facing(&mesh, [0.0, 0.0, 1.0]), 4.0 * (x * y).abs());
        }
    }

    #[test]
    fn a_face_that_shows_from_both_sides_takes_its_surface_s_others_with_it() {
        let models = models();
        let mut part: GfxObj = portal(models.files(), BOX).expect("a box");
        // One of the five that are red.
        part.polygons[0].sides_type = 1;
        let mesh = models.faces(&part.vertex_array, &part.polygons, &part.surfaces);
        assert_eq!(mesh.faces.len(), 12 + 10);
        assert_eq!(facing(&mesh, [0.0, 1.0, 0.0]), 4.0 + 4.0);
        assert_eq!(facing(&mesh, [0.0, 0.0, 1.0]), 4.0 + 4.0);
        assert_eq!(
            facing(&mesh, [0.0, 0.0, -1.0]),
            4.0,
            "the green top has no back"
        );
    }

    #[test]
    fn a_picture_with_holes_is_a_mask_and_comes_after_what_hides() {
        let pane = model(PANE).expect("a pane");
        assert_eq!((pane.faces.len(), pane.solid, pane.masks.len()), (2, 0, 1));
        assert!(
            pane.faces.iter().all(|f| f.mask == 1),
            "its picture is once"
        );
        // Its spots are the picture's, west to east and down from the top.
        for c in &pane.corners {
            let [u, v] = [c.spot & 0xFFFF, c.spot >> 16]
                .map(|h| half::value(u16::try_from(h).expect("a half")));
            assert_eq!([u, v], [c.at[0] / 4.0 + 0.5, 1.0 - c.at[2] / 4.0]);
        }
        let mut both = Mesh::default();
        both.add(&pane, &Frame::default(), Vec3::new(1.0, 1.0, 1.0));
        let part = model(BOX).expect("a box");
        both.add(&part, &Frame::default(), Vec3::new(1.0, 1.0, 1.0));
        let both = both.finish();
        assert_eq!((both.faces.len(), both.solid), (14, 12));
        assert!(both.faces[..12].iter().all(|f| f.mask == 0));
    }

    #[test]
    fn a_doorway_is_open_and_a_wall_is_not() {
        let room = |structure| {
            let shape = RoomShape {
                environment: DataId(0x0D00_0001),
                structure,
                surfaces: Box::new([DataId(0x0800_0004)]),
            };
            models().room(&shape, &mut Vec::new())
        };
        // The doorway is to the south, so it would face north.
        let north = [0.0, 1.0, 0.0];
        assert_eq!(facing(&room(0).expect("the hall"), north), 0.0);
        assert_eq!(facing(&room(1).expect("the vault"), north), 120.0);
        assert!(room(2).is_none());
    }

    #[test]
    fn what_the_files_lack_is_no_model() {
        assert!(model(DataId(0x0100_9999)).is_none());
        assert!(model(DataId(0x0200_9999)).is_none());
        assert!(model(DataId(0)).is_none());
    }
}
