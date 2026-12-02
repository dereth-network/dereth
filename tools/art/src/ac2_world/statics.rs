//! AC2's placed statics in AC1's formats: the fixed things AC2's landblocks place (walls, gates,
//! towers, bridges, forts, ruins, houses' shells, fences, props), each made once as an AC1 model
//! and placed as an AC1 landblock static at AC2's own place.
//!
//! **What is taken:** every entity a landblock places that AC2 draws (its drawn kinds), whose parts
//! resolve to meshes as AC2 places them (its posed bones, its part groups' connection points, its
//! scale). Spawned things (doors, creatures, characters) are not placed by landblocks and are not
//! here. Placements on AC2's placeholder land, left out as sea, are left out with it.
//!
//! **What moves** ([`stance`]): AC2 draws a mesh weighted to bones as stored when nothing plays it,
//! and so it is made. An object whose look has a behavior table plays through a body, posed as AC2
//! poses it: a tree or plant (the swaying table) is made at rest, every bone at its default pose,
//! as AC1's own trees stand still, but for a swaying thing that hangs (a torch's tassel, modeled
//! straight out), made as its idle first holds it ([`hangs`]); any other's idle is sampled 30
//! times a second, and when nothing in it moves it is made in the pose it holds. One that moves is made an AC1 setup whose default
//! animation is that idle, cut where it comes back to its start ([`make_mover`]): a part for each mesh carried whole
//! by a bone, and for each bone of a mesh wholly weighted to single bones; a part that moves has no
//! collision. One whose meshes bend as it moves (a banner, a flag) is frozen in the frame of its
//! idle nearest its rest ([`make_frozen`]), but for a creature standing on AC2's ground, which is
//! left out (a figure on a pedestal stays, a statue).
//!
//! **Models:** each part's most detailed level, its vertices moved into the entity's frame (its
//! pose, its attachment, its scale) and every part laid into one AC1 model (more where one would
//! pass AC1's vertex limit). Collision is AC2's own: each mesh's physics polygons, a part without
//! them colliding with nothing. AC2 tests them where the mesh stores them, in the placed object's
//! own frame, whatever its part's place, pose or scale, so they stay there while the part is drawn
//! where it stands; only the object's own scale along each axis (its entity's times its look's,
//! a negative one turning it over) applies to them, as it does to its parts. An object none of
//! whose parts has any collides as AC2 has it, by its setup's upright cylinders, else its spheres,
//! scaled by its scale's height: they are its AC1 setup's own. An object AC2's player walks
//! through has none of these: its entities' ethereal properties make it of a physics type the
//! player passes ([`players_pass`]).
//!
//! **Materials:** each as AC2 makes it ready to draw: its template's own parameters, then its
//! instance's modifiers, then the changes the part's look makes to it (its appearance's), the last
//! diffuse picture and color named winning. Pictures are AC2's own blocks at AC2's own size
//! ([`crate::ac2_world::art::Pictures`]), the pictures made for one language from the English file;
//! one mostly clear is drawn two-sided, blended by its alpha where AC2 blends rather than tests it, else cut out.
//! Where the diffuse stage shows no picture, or one the install does not hold, AC2 draws white
//! times the material's color, and so the static is drawn in that
//! color; a material whose color is clear is not drawn (an object drawn clear keeps its collision).
//!
//! **Placement:** AC2's origin is AC1's and a meter is a meter, so a static stands at AC2's world
//! position in whichever AC1 block holds it, turned as AC2 turns it, and raised or lowered by as
//! much as the converted ground differs from AC2's where AC2 sets it into the ground
//! ([`crate::ac2_world::buried`]), or at its origin when it is set into none, so it stands on the ground
//! it stood on. Statics that stand against each other (a bridge's spans, its pillar and the walls
//! they reach) move by one amount, taken over all of them ([`crate::ac2_world::joined`]), so they
//! stay together as AC2 has them. A static standing on AC2's ground (a table, a barrel, a tent) is
//! set down on its own feet instead, so none of them stands off the converted ground
//! ([`crate::ac2_world::grounded`]).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use crate::ac2_look::source::Ac2;
use auberean_animation::body::PartPose;
use auberean_animation::skin::{influences, skin_vertex, Influences};
use auberean_animation::{Body, CachedRecords};
use auberean_assets::landblock::LandblockInfo as Ac2Info;
use auberean_assets::mesh::Mesh;
use auberean_assets::setup::BoneTransform;
use auberean_dat::locate::DatName;
use auberean_world::look::PartLook;
use auberean_world::math::Mat4;
use auberean_world::place::{parts_of, Part, DRAWN_KINDS};
use auberean_world::records::WorldRecords;
use dereth_assets::geometry::{CylSphere, Placement, SetupOrder};
use dereth_assets::world::ObjectEntry;
use dereth_assets::{GfxObj, Polygon, Setup, Sphere, SwVertex, VertexArray};
use dereth_primitives::frame::V3;
use dereth_primitives::{DataId, EraId, Frame, Quat, Vec3};

use crate::ac2_world::buried::{self, Cover, Point};
use crate::ac2_world::effects;
use crate::ac2_world::grounded;
use crate::ac2_world::joined::{self, Member};

use crate::ac2_world::art::{Ids, Pictures, Records};
use dereth_ac2_convert::surface::{surface_of, Shown};

/// The most levels of detail a static's models can be given (`--levels`). By default they are
/// given one, the most detailed: AC2's coarser levels add about 68 MB to the overlay and drew
/// no faster where measured.
pub const MAX_LEVELS: usize = 3;
/// AC1 models keep at most this many vertices: each vertex stores its own number as a signed
/// 16-bit value, though the polygons name them by unsigned 16-bit numbers (up to 65,536). A mesh
/// with more is cut into several models ([`cut_to_fit`]).
const MAX_VERTICES: usize = 32_767;
/// AC2's block side, meters; AC1's.
const AC2_BLOCK: f64 = 160.0;
const AC1_BLOCK: f64 = 192.0;

/// A placed static's model: AC2's entity record (or visual description) and the scale it is made
/// at, in thousandths so the key is exact.
type ModelKey = (u32, [i32; 3]);

/// What the statics' conversion made: per AC1 block, the statics to add; and a line per model.
pub struct Statics {
    pub by_block: BTreeMap<(usize, usize), Vec<ObjectEntry>>,
    pub tsv: String,
    pub placed: usize,
    pub models: usize,
    /// Placements passed over, by why.
    pub left_out: BTreeMap<&'static str, usize>,
    /// Each placed static's box on the ground, world meters: west, south, east, north.
    pub footprints: Vec<(f64, f64, f64, f64)>,
    /// The footprints of the statics standing on AC2's ground ([`grounded`]).
    pub grounded_footprints: Vec<(f64, f64, f64, f64)>,
    /// Each placed static's points to cover, and what of it shows on wet squares or past the cap.
    pub covers: Vec<Cover>,
    /// A line per placed static left showing more than the tolerance (past the cap, or on a
    /// square with a water corner).
    pub showing_tsv: String,
    /// Placements whose height was taken from where they are set into the ground, and of those,
    /// how many stand more than half a meter from where their origin alone put them.
    pub set_in: usize,
    pub moved: usize,
    /// Placements standing on AC2's ground ([`grounded`]), and of those, how many stand lower
    /// than their own ground alone would have stood them.
    pub grounded: usize,
    pub grounded_lower: usize,
    /// Placements lowered to settle them where the converted ground sags ([`buried::settle`]).
    pub settled: usize,
    /// The groups of placements that stand against each other and move as one
    /// ([`crate::ac2_world::joined`]): how many, and how many placements are in them; and a line
    /// per group, the ones whose pieces would have moved apart most first.
    pub groups: usize,
    pub grouped: usize,
    /// The placements too wide to join any ([`joined::WIDEST`]), by AC2 object.
    pub too_wide: BTreeMap<u32, usize>,
    pub joined_tsv: String,
    /// How the placed models' materials are drawn: per way, the models with a material drawn
    /// that way and their placements.
    pub surfaces: BTreeMap<&'static str, (usize, usize)>,
    /// A line per placed model's material not drawn with its own picture as AC2 makes it ready.
    pub surfaces_tsv: String,
    /// How the placed models were made: per way, the models and their placements.
    pub made: BTreeMap<&'static str, (usize, usize)>,
    /// A line per placed model that has weights or a behavior table, and how it was made.
    pub made_tsv: String,
    /// A line per object and reason its placements are left out for (it draws nothing, it bends
    /// as it moves, it stands on placeholder land...), and how many.
    pub left_tsv: String,
    /// The shapes each placed static's AC2 entity asks scenery to keep clear, in its own frame,
    /// by its AC1 object: the first entity of that object that asks for any.
    pub clearances: BTreeMap<u32, dereth_scenery::layer::Clearance>,
    /// The placements of objects that draw nothing but an effect, made AC1 objects that play
    /// its particles ([`effects`]), and of drawn objects that play effects too; and a line per
    /// such object and scale, and what it became.
    pub effects: usize,
    pub mesh_effects: usize,
    pub effects_tsv: String,
    /// The placed models that collide by AC2's cylinders or spheres, having no polygons to
    /// collide with, and their placements.
    pub rounded: (usize, usize),
    /// The placed models AC2's player walks through, made without the collision they have, and
    /// their placements.
    pub passed: (usize, usize),
    /// The statics asked for as buildings' shells ([`crate::ac2_world::rooms`]), made but not placed.
    pub shells: Vec<Shell>,
    /// Every placement's collision as it stands ([`crate::ac2_world::ledges`]), and each model's collision
    /// at a scale of 1 by its AC2 object.
    pub solids: Vec<Solid>,
    pub collisions: BTreeMap<u32, Collision>,
    /// The effects' pictures and empty part, which the objects in AC2's cells share
    /// ([`CellObjects::sharing`]).
    pub shared: effects::Shared,
    /// The surfaces of the placed models and the buildings' shells that AC2 details: by surface,
    /// its detail picture list and the picture's scale across and down ([`Model::details`]).
    pub details: BTreeMap<u32, (u32, [f32; 2])>,
}

/// Where a placed static's collision stands: its model, scale and frame, its AC1 block and its
/// place in the world, whether it is a building's shell, and AC2's block and the entity's index
/// there.
#[derive(Clone, Debug)]
pub struct Solid {
    pub object: u32,
    pub scale: Vec3,
    pub block: (usize, usize),
    /// Its frame in its block, and its origin in world meters.
    pub frame: Frame,
    pub world: (f64, f64, f64),
    pub shell: bool,
    pub ac2: (usize, usize, usize),
}

impl Solid {
    /// Its collision polygons in world meters, `collision` being its model's at a scale of 1.
    #[must_use]
    pub fn polygons(&self, collision: &Collision) -> Vec<Vec<[f64; 3]>> {
        let at = Frame::new(Vec3::ZERO, self.frame.rotation);
        let k = self.scale;
        collision
            .rings
            .iter()
            .map(|r| {
                r.iter()
                    .filter_map(|&i| collision.points.get(usize::from(i)))
                    .map(|p| {
                        let v = dereth_primitives::frame::localtoglobal(
                            &at,
                            Vec3::new(p.x * k.x, p.y * k.y, p.z * k.z),
                        );
                        [
                            self.world.0 + f64::from(v.x),
                            self.world.1 + f64::from(v.y),
                            self.world.2 + f64::from(v.z),
                        ]
                    })
                    .collect()
            })
            .collect()
    }
}

/// How far past its own block a static's collision reaches before another block takes a copy of
/// it, meters.
const PAST_EDGE: f32 = 0.05;

/// A placed static's collision where it reaches past its own block: AC1 meets a static only from
/// the cells of the blocks loaded when its own block is, so a block loaded after it never takes
/// the static's collision and a body walks through that part of it. Each other block the
/// collision reaches takes a copy of it that only collides, its origin brought inside that block
/// (a static whose origin is in another block is no static of this one) and its polygons moved
/// to stand where the static's do. Answers the copies made and the statics they were made for.
///
/// # Errors
/// A record that will not encode.
pub(crate) fn cross_block_copies(
    st: &mut Statics,
    ids: &mut Ids,
    out: &mut Records,
) -> Result<(usize, usize), String> {
    let mut copies: Vec<((usize, usize), ObjectEntry)> = Vec::new();
    let mut statics = 0;
    for s in &st.solids {
        let Some(c) = st.collisions.get(&s.object) else {
            continue;
        };
        let made = copies_beyond(s.block, s.frame, s.scale, c);
        statics += usize::from(!made.is_empty());
        for (block, frame, moved) in made {
            let id = collision_setup(&moved, ids, out)?;
            copies.push((block, ObjectEntry { id, frame }));
        }
    }
    let made = copies.len();
    for (b, e) in copies {
        st.by_block.entry(b).or_default().push(e);
    }
    Ok((made, statics))
}

/// The copies [`cross_block_copies`] makes of collision `c`, placed at `frame` in `block` at
/// `scale`: each other block it reaches, the copy's frame there and its polygons, scaled, about
/// that frame.
fn copies_beyond(
    block: (usize, usize),
    frame: Frame,
    scale: Vec3,
    c: &Collision,
) -> Vec<((usize, usize), Frame, Collision)> {
    let (q, o, k) = (frame.rotation, frame.origin, scale);
    let points: Vec<Vec3> = c
        .points
        .iter()
        .map(|p| Vec3::new(p.x * k.x, p.y * k.y, p.z * k.z))
        .collect();
    let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for p in &points {
        let v = crate::ac2_world::rooms::turn(q, *p);
        let (x, y) = (o.x + v.x, o.y + v.y);
        lo = (lo.0.min(x), lo.1.min(y));
        hi = (hi.0.max(x), hi.1.max(y));
    }
    #[allow(clippy::cast_possible_truncation)]
    let span = |a: f32, b: f32| {
        let first = ((a + PAST_EDGE) / BLOCK_M).floor() as i64;
        let last = ((b - PAST_EDGE) / BLOCK_M).floor() as i64;
        first..=last
    };
    let back = Quat {
        w: q.w,
        x: -q.x,
        y: -q.y,
        z: -q.z,
    };
    let mut out = Vec::new();
    for dx in span(lo.0, hi.0) {
        for dy in span(lo.1, hi.1) {
            if (dx, dy) == (0, 0) {
                continue;
            }
            let (Some(nx), Some(ny)) = (
                usize::try_from(i64::try_from(block.0).unwrap_or(-1) + dx).ok(),
                usize::try_from(i64::try_from(block.1).unwrap_or(-1) + dy).ok(),
            ) else {
                continue;
            };
            if nx > LAST_BLOCK || ny > LAST_BLOCK {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let there = Vec3::new(o.x - dx as f32 * BLOCK_M, o.y - dy as f32 * BLOCK_M, o.z);
            let at = Vec3::new(
                there.x.clamp(INSIDE, BLOCK_M - INSIDE),
                there.y.clamp(INSIDE, BLOCK_M - INSIDE),
                o.z,
            );
            let shift = crate::ac2_world::rooms::turn(back, there.sub(at));
            out.push((
                (nx, ny),
                Frame::new(at, q),
                Collision {
                    points: points.iter().map(|p| p.add(shift)).collect(),
                    rings: c.rings.clone(),
                },
            ));
        }
    }
    out
}

/// A block's side, meters; how far inside its block a copy's origin stands; the last block on a
/// side of AC1's world.
const BLOCK_M: f32 = 192.0;
const INSIDE: f32 = 0.01;
const LAST_BLOCK: usize = 0xFE;

/// A static made to stand as a building's shell: where AC2 places it, and where and how it stands
/// in AC1's world.
#[derive(Clone, Debug)]
pub struct Shell {
    /// AC2's block and the index of the entity among the block's.
    pub ac2: (usize, usize, usize),
    /// The AC1 block it stands in, and its frame there.
    pub block: (usize, usize),
    pub frame: Frame,
    /// Its place in AC2's world, meters: x, y, and its height.
    pub ac2_at: (f64, f64, f64),
    /// Its scale in thousandths, its drawn models and its collision.
    pub scale: [i32; 3],
    pub parts: Vec<DataId>,
    pub collision: Option<Collision>,
}

/// Where a placement went, to be raised or lowered with its group once every placement is known.
enum Slot {
    /// The `n`th static of AC1 block `block`.
    Static((usize, usize), usize),
    /// The `n`th building's shell.
    Shell(usize),
}

/// A placement whose height waits on its group ([`joined`]).
struct Pending {
    slot: Slot,
    /// Its collision, by its place among the solids.
    solid: Option<usize>,
    /// Its AC2 height, its object, its place in AC2's world (x, y), and its AC1 block.
    oz: f64,
    object: u32,
    at: (f64, f64),
    block: (usize, usize),
    /// Its points under AC2's ground, with the converted squares they lie on, and where each
    /// lies in AC2's world (x, y).
    buried: Vec<(Point, (usize, usize))>,
    buried_at: Vec<(f64, f64)>,
    /// The converted ground less AC2's at its origin, and whether that square has a water corner.
    at_origin: Option<(f64, bool)>,
    /// Its feet and where each lies in AC2's world (x, y), when it stands on AC2's ground
    /// ([`grounded`]).
    feet: Option<Vec<(Point, (f64, f64))>>,
    /// Its box in AC2's world, and its scale and turn there (none for an effect alone).
    piece: joined::Piece,
    shape: Option<(auberean_primitives::Vec3, auberean_primitives::Quat)>,
}

impl Pending {
    fn member(&self) -> Member {
        Member {
            points: self.buried.iter().map(|p| p.0).collect(),
            origin_dry: self.at_origin.filter(|o| !o.1).map(|o| o.0),
        }
    }

    /// The height its own ground alone would give it.
    fn own(&self) -> f64 {
        let pts: Vec<Point> = self.buried.iter().map(|p| p.0).collect();
        buried::shift(&pts)
            .or(self.at_origin.map(|o| o.0))
            .map_or_else(|| crate::ac2_world::table::lower(self.oz), |s| self.oz + s)
    }
}

/// A static's models, made once at its own size: their ids, their box ([`box_of`]), and their
/// counts.
pub(crate) struct Model {
    parts: Vec<DataId>,
    lo: Vec3,
    hi: Vec3,
    /// The farthest any vertex stands from the upright through the origin.
    xy: f32,
    /// Every vertex of its most detailed level, in the entity's frame at scale 1.
    verts: Vec<Vec3>,
    /// Its collision, in the entity's frame at scale 1, and the model made of it at that scale.
    collision: Option<Collision>,
    collision_part: Option<DataId>,
    triangles: usize,
    physics: usize,
    /// How far its collision stands from where its parts are drawn, at most, meters: kept where
    /// its meshes store it while their parts stand elsewhere.
    kept: f32,
    /// Each material its meshes draw with: the AC2 material, the picture list it shows (0 for
    /// none), and how it is drawn ([`Shown`]'s ways).
    shown: std::collections::BTreeSet<(u32, u32, &'static str)>,
    /// Each surface its parts draw with whose material AC2 details: the detail's picture list and
    /// its scale across and down ([`dereth_ac2_convert::surface::detail_of`]).
    details: BTreeMap<DataId, (u32, [f32; 2])>,
    /// How it was made ([`MADE_STILL`] and the others).
    made: &'static str,
    /// How far the pose it was made in stands from the idle's first frame, meters (a tree at
    /// rest; 0 for the others).
    off: f32,
    /// A moving static's frames at 30 a second, each part's frame in the object's; and whether
    /// its idle comes back to its start in them (else they end where it comes nearest).
    frames: Option<Vec<Vec<Frame>>>,
    looped: bool,
    /// What it collides with when none of its parts has physics polygons.
    rounds: Rounds,
    /// AC2's player walks through it ([`players_pass`]), so it was made without the polygons,
    /// cylinders or spheres it has.
    passed: bool,
}

/// The physics types AC2's player passes through as it moves: its template's movement
/// ethereality (its qualities record's), a player in no kingdom.
const PLAYER_PASSES: u64 = 0x0620_0010;

/// The property group whose truth values set or clear an object's physics types.
const ETHEREAL_GROUP: u32 = 0x4000_0003;

/// The value type of a flag property: the only kind with a bit in a physics-type mask, the number
/// its descriptor carries.
const FLAG_KIND: u32 = 0x4000_0001;

/// Whether AC2's player walks through an object made from `object` (an entity, a look or a setup)
/// and placed with properties of its own, `own`. AC2 gives a placed object the physics types its
/// entities' ethereal properties set: those of the entities it is made from first, the farthest
/// first, then its own, each truth value setting or clearing its bit. (Outside, it is of the
/// outdoor scenery's type besides, which the player does not pass.) The player passes an object of
/// a type its movement passes through.
pub(crate) fn players_pass(
    wr: &WorldRecords,
    object: u32,
    own: Option<&auberean_assets::property::PropertyCollection>,
) -> bool {
    use auberean_world::place::PlaceRecords as _;
    let Some(list) = wr.context().properties() else {
        return false;
    };
    let mut chain = Vec::new();
    let mut id = object;
    for _ in 0..auberean_assets::entity::CHAIN_LIMIT {
        if id >> 24 != 0x47 {
            break;
        }
        let Some(e) = wr.entity(auberean_primitives::DataId(id)) else {
            break;
        };
        id = e.object.unwrap_or(0);
        chain.push(e);
    }
    let mut types = 0u64;
    let collections = chain
        .iter()
        .rev()
        .filter_map(|e| e.properties.as_ref())
        .chain(own);
    for g in collections.flat_map(|c| c.groups.iter()) {
        if g.group != ETHEREAL_GROUP {
            continue;
        }
        for p in &g.properties {
            let auberean_assets::property::PropertyValue::Bool(on) = p.value else {
                continue;
            };
            let Some(d) = list.descriptor(p.id).filter(|d| d.value_kind == FLAG_KIND) else {
                continue;
            };
            if d.data >= 64 {
                continue;
            }
            // The bit as AC2 builds it: a 32-bit shift (its count taken modulo 32) widened with its
            // sign.
            #[allow(clippy::cast_sign_loss)]
            let bit = i64::from(1i32.wrapping_shl(d.data)) as u64;
            if on {
                types |= bit;
            } else {
                types &= !bit;
            }
        }
    }
    types & PLAYER_PASSES != 0
}

/// What AC2 has an object collide with when none of its parts has physics polygons: its setup's
/// upright cylinders, else its spheres, in its frame at its own scale's height, as AC2 scales
/// them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Rounds {
    cylinders: Vec<CylSphere>,
    spheres: Vec<Sphere>,
}

impl Rounds {
    /// Object `object`'s, from its look's root setup, at `scale` (its entities' and its look's):
    /// none when one of its parts' meshes, `meshes`, has a physics tree.
    fn of(
        wr: &WorldRecords,
        object: u32,
        meshes: &[Option<Mesh>],
        scale: auberean_primitives::Vec3,
    ) -> Self {
        use auberean_world::place::PlaceRecords as _;
        if meshes
            .iter()
            .flatten()
            .any(|m| m.physics_tree.is_some() && !m.physics_polygons.is_empty())
        {
            return Self::default();
        }
        let mut id = auberean_primitives::DataId(object);
        for _ in 0..8 {
            if id.0 >> 24 != 0x47 {
                break;
            }
            id = wr.entity(id).and_then(|e| e.object).map_or(
                auberean_primitives::DataId::NONE,
                auberean_primitives::DataId,
            );
        }
        let root = match id.0 >> 24 {
            0x04 => Some(id),
            0x1F => auberean_world::look::Look::of_record(wr, id)
                .ok()
                .and_then(|look| look.groups.get(look.root?).map(|g| g.setup)),
            _ => None,
        };
        let Some(setup) = root.and_then(|r| wr.get::<auberean_assets::setup::Setup>(r.0)) else {
            return Self::default();
        };
        let k = scale.z.abs();
        let v = |p: auberean_primitives::Vec3| Vec3::new(p.x * k, p.y * k, p.z * k);
        Self {
            cylinders: setup
                .cylinders
                .iter()
                .map(|c| CylSphere {
                    low_pt: v(c.low),
                    radius: c.radius * k,
                    height: c.height * k,
                })
                .collect(),
            spheres: setup
                .spheres
                .iter()
                .map(|s| Sphere {
                    center: v(s.center),
                    radius: s.radius * k,
                })
                .collect(),
        }
    }

    /// At a further scale of `k` (its height), raised `lift` meters.
    fn placed(&self, k: f32, lift: f32) -> (Vec<CylSphere>, Vec<Sphere>) {
        let at = |p: Vec3| Vec3::new(p.x * k, p.y * k, p.z * k + lift);
        (
            self.cylinders
                .iter()
                .map(|c| CylSphere {
                    low_pt: at(c.low_pt),
                    radius: c.radius * k,
                    height: c.height * k,
                })
                .collect(),
            self.spheres
                .iter()
                .map(|s| Sphere {
                    center: at(s.center),
                    radius: s.radius * k,
                })
                .collect(),
        )
    }
}

impl Model {
    /// Whether it plays its idle (its parts move).
    pub(crate) const fn moves(&self) -> bool {
        self.frames.is_some()
    }

    /// Whether it has a collision of its own.
    pub(crate) const fn collides(&self) -> bool {
        self.collision.is_some()
    }

    /// Its drawn models.
    pub(crate) fn parts(&self) -> &[DataId] {
        &self.parts
    }

    /// The farthest any vertex stands from the upright through its origin, at scale 1.
    pub(crate) const fn reach(&self) -> f32 {
        self.xy
    }

    /// Whether it can lean ([`Self::sheared`]): it neither collides, by polygons or by cylinders
    /// and spheres, nor moves.
    pub(crate) fn leans(&self) -> bool {
        self.collision.is_none()
            && self.frames.is_none()
            && self.rounds.cylinders.is_empty()
            && self.rounds.spheres.is_empty()
    }

    /// The model leaning along its own y axis: each vertex raised `fall` meters for every meter it
    /// stands along that axis from the origin, so that turned as AC1 turns an object it aligns to
    /// the slope (its y axis drawn pointing up the slope), on a slope that rises as much, it lies
    /// along the slope and still stands upright. `None` for a model that
    /// collides, moves or has coarser levels: those stand as built.
    ///
    /// # Errors
    /// A part of `out`'s that will not read or write.
    pub(crate) fn sheared(
        &self,
        fall: f32,
        ids: &mut Ids,
        out: &mut Records,
    ) -> Result<Option<Self>, String> {
        use dereth_assets::Decode as _;
        if !self.leans() {
            return Ok(None);
        }
        let lean = |p: Vec3| Vec3::new(p.x, p.y, p.z + fall * p.y);
        let mut parts = Vec::with_capacity(self.parts.len());
        for part in &self.parts {
            let bytes = out
                .0
                .get(part)
                .ok_or_else(|| format!("{part:?}: not made here"))?;
            let g = GfxObj::decode_payload(*part, bytes).map_err(|e| format!("{part:?}: {e}"))?;
            if g.did_degrade.is_some() || !g.physics_polygons.is_empty() {
                return Ok(None);
            }
            let va = VertexArray {
                vertex_type: g.vertex_array.vertex_type,
                vertices: g
                    .vertex_array
                    .vertices
                    .iter()
                    .map(|v| SwVertex {
                        position: lean(v.position),
                        ..v.clone()
                    })
                    .collect(),
            };
            let drawing = dereth_builder::bsp::drawing(&va, &g.polygons);
            let sort_center = drawing
                .nodes
                .first()
                .and_then(|n| n.sphere)
                .map_or(Vec3::ZERO, |s| s.center);
            let id = ids.next(0x01);
            let made = GfxObj {
                id,
                vertex_array: va,
                sort_center,
                drawing_bsp: Some(drawing),
                ..g
            };
            out.add(
                id,
                made.encode_for(EraId::Eor)
                    .map_err(|e| format!("{id:?}: {e}"))?,
            );
            parts.push(id);
        }
        let verts: Vec<Vec3> = self.verts.iter().map(|&p| lean(p)).collect();
        let (lo, hi) = bounds(verts.iter().copied());
        Ok(Some(Self {
            parts,
            lo,
            hi,
            verts,
            shown: self.shown.clone(),
            details: self.details.clone(),
            frames: None,
            collision: None,
            collision_part: None,
            rounds: Rounds::default(),
            ..*self
        }))
    }
}

/// The AC2 install's world records, for the placements and their parts.
pub(crate) fn world_records(dir: &Path) -> Result<WorldRecords, String> {
    let open = |n: DatName| {
        let p = n.in_dir(dir);
        auberean_dat::DatFile::open(&p).map_err(|e| format!("{}: {e}", p.display()))
    };
    let portal = open(DatName::Portal)?;
    let cell = open(DatName::Cell(1))?;
    let ctx = auberean_assets::Context::from_portal(&portal)
        .map_err(|e| format!("AC2 property list: {e:?}"))?;
    Ok(WorldRecords::new(portal, cell, None, ctx))
}

/// The AC1 block and block-local point of world point `(x, y)` meters, if it lies in AC1's world.
#[must_use]
pub fn ac1_place(x: f64, y: f64) -> Option<((usize, usize), (f64, f64))> {
    let (bx, by) = ((x / AC1_BLOCK).floor(), (y / AC1_BLOCK).floor());
    if !(0.0..255.0).contains(&bx) || !(0.0..255.0).contains(&by) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let block = (bx as usize, by as usize);
    Some((block, (x - bx * AC1_BLOCK, y - by * AC1_BLOCK)))
}

/// A scale in thousandths, the model key's.
fn milli(s: auberean_primitives::Vec3) -> [i32; 3] {
    #[allow(clippy::cast_possible_truncation)]
    // LINT-OK: a scale in thousandths, a few thousand at most.
    let m = |v: f32| (f64::from(v) * 1000.0).round() as i32;
    [m(s.x), m(s.y), m(s.z)]
}

/// The objects AC2 places in its interior cells, made as AC1 statics: each object's models made
/// once at its own size, and its setup once at each scale it is placed at. What they make is
/// numbered in the props band ([`Ids::props`]), apart from the rest of the land.
///
/// Each plays its effects' particles, as AC2's do: a brazier's flame, the beam of fire over a
/// forge's lamp. One that draws nothing else stands as a part that draws nothing
/// ([`effects::played_setup`]). The effects' lights are left out: a cell takes its lights from
/// the ones AC2 lists for its dungeon.
///
/// Every entity a cell lists is placed or left out with its reason, an entity of a kind no cell
/// draws among them, and each object and scale is listed with what it became ([`Self::table`]).
pub(crate) struct CellObjects {
    ids: Ids,
    models: BTreeMap<u32, Result<Model, &'static str>>,
    setups: BTreeMap<ModelKey, DataId>,
    creatures: std::collections::BTreeSet<u32>,
    /// The setups of the objects that draw nothing but play an effect, by object and scale.
    effect_setups: BTreeMap<ModelKey, Result<DataId, &'static str>>,
    /// The drawn objects that play an effect too, and the objects whose effects give lights.
    plays: std::collections::BTreeSet<ModelKey>,
    lit: std::collections::BTreeSet<ModelKey>,
    /// The effects' pictures and empty part, shared with the land's statics.
    shared: effects::Shared,
    /// The objects placed, and those left out by why.
    pub(crate) placed: usize,
    pub(crate) left: BTreeMap<&'static str, usize>,
    /// Of those placed, the ones that draw nothing but an effect's particles, the drawn ones that
    /// play an effect's particles too, and those whose effects' lights are left out.
    pub(crate) effects: usize,
    pub(crate) playing: usize,
    pub(crate) lights_left: usize,
    /// What each object became at each scale, and how many of its placements did.
    became: BTreeMap<(ModelKey, Became), usize>,
}

/// What an object AC2 places in a cell became at one scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Became {
    /// Drawn by its setup, and whether it plays an effect's particles too.
    Drawn(DataId, bool),
    /// Drawing nothing but an effect's particles, by its setup.
    Particles(DataId),
    /// Left out, and why.
    Left(&'static str),
}

/// Why an entity a cell or a landblock lists is left out: AC2 draws none of its kind.
pub const NOT_DRAWN_KIND: &str = "not a drawn kind";
/// Why an entity a cell or a landblock lists is left out: it names no object or no place.
pub const NO_PLACE: &str = "no object or no place";
/// Why a landblock's static is left out: it stands on AC2's placeholder land, left out as sea.
const ON_PLACEHOLDER: &str = "on placeholder land left out";
/// Why a landblock's static is left out: the world's list leaves it out.
const BY_THE_LIST: &str = "left out by the world's list";
/// Why a landblock's static is left out: it stands outside AC1's world.
const OUTSIDE_AC1: &str = "outside AC1's world";

impl Default for CellObjects {
    fn default() -> Self {
        Self::sharing(effects::Shared::default())
    }
}

/// Why an object that draws nothing is left out of a cell: its effects give only light.
const ONLY_LIGHT: &str = effects::ONLY_LIGHT;

/// The particles AC2's `object` placed at `scale` plays, without the lights its effects give (its
/// key put in `lit` when they give any), or why it plays none. The particles' records are numbered
/// from `ids`, borrowing the kinds they do not number from `land_ids` ([`Ids::borrowing`]).
#[allow(clippy::too_many_arguments)]
fn particles(
    wr: &WorldRecords,
    ac2: &Ac2,
    key: ModelKey,
    scale: auberean_primitives::Vec3,
    shared: &mut effects::Shared,
    lit: &mut std::collections::BTreeSet<ModelKey>,
    ids: &mut Ids,
    land_ids: &mut Ids,
    out: &mut Records,
) -> Result<Result<effects::Played, &'static str>, String> {
    let played = ids.borrowing(land_ids, |ids| {
        effects::effects_of(wr, ac2, key.0, scale, shared, ids, out)
    })?;
    Ok(played.and_then(|p| {
        if !p.lights.is_empty() {
            lit.insert(key);
        }
        if p.emitters == 0 {
            return Err(ONLY_LIGHT);
        }
        Ok(effects::Played {
            lights: BTreeMap::new(),
            ..p
        })
    }))
}

impl CellObjects {
    /// Cell objects whose effects share `shared`'s pictures and part with the land's statics.
    pub(crate) fn sharing(shared: effects::Shared) -> Self {
        Self {
            ids: Ids::props(),
            models: BTreeMap::new(),
            setups: BTreeMap::new(),
            creatures: std::collections::BTreeSet::new(),
            effect_setups: BTreeMap::new(),
            plays: std::collections::BTreeSet::new(),
            lit: std::collections::BTreeSet::new(),
            shared,
            placed: 0,
            left: BTreeMap::new(),
            effects: 0,
            playing: 0,
            lights_left: 0,
            became: BTreeMap::new(),
        }
    }

    /// One placement of `key`, which became `became`.
    fn count(&mut self, key: ModelKey, became: Became) {
        match became {
            Became::Left(why) => *self.left.entry(why).or_default() += 1,
            Became::Drawn(_, plays) => {
                self.placed += 1;
                self.playing += usize::from(plays);
            }
            Became::Particles(_) => {
                self.placed += 1;
                self.effects += 1;
            }
        }
        if !matches!(became, Became::Left(_)) {
            self.lights_left += usize::from(self.lit.contains(&key));
        }
        *self.became.entry((key, became)).or_default() += 1;
    }

    /// What each object placed in a cell became at each scale, and how many of its placements
    /// did, by object and scale.
    pub(crate) fn became(&self) -> impl Iterator<Item = (ModelKey, Became, usize)> + '_ {
        self.became.iter().map(|(&(k, b), &n)| (k, b, n))
    }

    /// `cell-objects.tsv`: each AC2 object the cells place and the scale it is placed at, what it
    /// became (drawn, drawn playing an effect, an effect's particles alone, or left out and why),
    /// its AC1 setup, whether its effects' lights are left out, and its placements.
    #[must_use]
    pub(crate) fn table(&self) -> String {
        let mut s =
            String::from("ac2_object\tscale_milli\tbecame\tac1_setup\tlights_left\tplacements\n");
        for ((object, k), became, n) in self.became() {
            let (what, setup) = match became {
                Became::Drawn(setup, false) => ("drawn".to_owned(), Some(setup)),
                Became::Drawn(setup, true) => ("drawn, playing an effect".to_owned(), Some(setup)),
                Became::Particles(setup) => ("an effect's particles".to_owned(), Some(setup)),
                Became::Left(why) => (format!("left out: {why}"), None),
            };
            let setup = setup.map_or_else(|| "-".to_owned(), |d| format!("{:08X}", d.0));
            let lit = setup != "-" && self.lit.contains(&(object, k));
            let _ = writeln!(
                s,
                "{object:08X}\t{},{},{}\t{what}\t{setup}\t{lit}\t{n}",
                k[0], k[1], k[2]
            );
        }
        s
    }

    /// The objects AC2 places in `cell`, as AC1 statics standing at `place` of their AC2 block
    /// points: a cell's objects stand in its block's frame, as the cell does. They are its props,
    /// and in some of AC2's dungeons the whole of it, their cells' own meshes holding nothing to
    /// collide with but their doorways, so an object's collision comes with it. Each plays its
    /// effects' particles, their emitters and scripts numbered from `land_ids`. One that is not
    /// made, draws nothing and plays no particles, plays as a creature, or moves at an uneven
    /// scale is left out ([`Self::left`]), as is an entity of a kind AC2 does not draw or one
    /// that names no object or no place; each is listed with what it became ([`Self::table`]).
    ///
    /// # Errors
    /// A picture that will not read, or a record that will not encode.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn of_cell(
        &mut self,
        cell: &auberean_assets::landblock::Cell,
        place: &dyn Fn(Vec3) -> Vec3,
        wr: &WorldRecords,
        ac2: &Ac2,
        pictures: &mut Pictures,
        land_ids: &mut Ids,
        out: &mut Records,
        max_levels: usize,
    ) -> Result<Vec<ObjectEntry>, String> {
        let mut placed = Vec::new();
        for e in cell.entities.iter().flat_map(|g| g.entities.iter()) {
            let unit = [1000, 1000, 1000];
            if !e.kind.is_some_and(|k| DRAWN_KINDS.contains(&k)) {
                self.count((e.object.unwrap_or(0), unit), Became::Left(NOT_DRAWN_KIND));
                continue;
            }
            let (Some(object), Some(offset)) = (e.object, e.offset.as_ref()) else {
                self.count((e.object.unwrap_or(0), unit), Became::Left(NO_PLACE));
                continue;
            };
            if let std::collections::btree_map::Entry::Vacant(slot) = self.models.entry(object) {
                let ids = &mut self.ids;
                let mut m = make_model(wr, ac2, object, false, pictures, ids, out, max_levels)?;
                // One whose idle bends it is frozen ([`make_frozen`]).
                if matches!(m, Err(why) if why == MOVES_BENDING) {
                    m = make_frozen(wr, ac2, object, pictures, ids, out, max_levels)?;
                    if m.is_ok() && plays_as_creature(wr, object) {
                        self.creatures.insert(object);
                    }
                }
                slot.insert(m);
            }
            let scale = e
                .scale
                .unwrap_or(auberean_primitives::Vec3::new(1.0, 1.0, 1.0));
            let key = (object, milli(scale));
            let (o, r) = (offset.frame.origin, offset.frame.rotation);
            let frame = Frame::new(
                place(Vec3::new(o.x, o.y, o.z)),
                Quat {
                    w: r.w,
                    x: r.x,
                    y: r.y,
                    z: r.z,
                },
            );
            // One that draws nothing may still play an effect: its particles, on a part that draws
            // nothing.
            if matches!(&self.models[&object], Err(why) if *why == DRAWS_NOTHING || *why == NO_MESH)
            {
                if !self.effect_setups.contains_key(&key) {
                    let made = match particles(
                        wr,
                        ac2,
                        key,
                        scale,
                        &mut self.shared,
                        &mut self.lit,
                        &mut self.ids,
                        land_ids,
                        out,
                    )? {
                        Ok(p) => {
                            Ok(
                                effects::played_setup(p, &mut self.shared, &mut self.ids, out)?
                                    .setup,
                            )
                        }
                        Err(why) => Err(why),
                    };
                    self.effect_setups.insert(key, made);
                }
                match self.effect_setups[&key] {
                    Ok(setup) => {
                        placed.push(ObjectEntry { id: setup, frame });
                        self.count(key, Became::Particles(setup));
                    }
                    Err(why) => self.count(key, Became::Left(why)),
                }
                continue;
            }
            let model = match &self.models[&object] {
                Ok(_) if self.creatures.contains(&object) => Err(A_CREATURE),
                Ok(model) => Ok(model),
                Err(why) => Err(*why),
            };
            // A moving static turns its parts whole only at a scale the same along each axis.
            let even = (scale.x - scale.y).abs() < 1e-3 && (scale.x - scale.z).abs() < 1e-3;
            let model = model.and_then(|m| {
                if m.frames.is_some() && !(even && scale.x > 0.0) {
                    Err(MOVES_UNEVEN)
                } else {
                    Ok(m)
                }
            });
            let model = match model {
                Ok(m) => m,
                Err(why) => {
                    self.count(key, Became::Left(why));
                    continue;
                }
            };
            let setup = match self.setups.get(&key) {
                Some(&s) => s,
                None => {
                    // What it plays as well as what it draws: a brazier's flame.
                    let played = particles(
                        wr,
                        ac2,
                        key,
                        scale,
                        &mut self.shared,
                        &mut self.lit,
                        &mut self.ids,
                        land_ids,
                        out,
                    )?
                    .ok();
                    let s = setup_playing(model, key.1, 0.0, played.as_ref(), &mut self.ids, out)?;
                    if played.is_some() {
                        self.plays.insert(key);
                    }
                    self.setups.insert(key, s);
                    s
                }
            };
            placed.push(ObjectEntry { id: setup, frame });
            self.count(key, Became::Drawn(setup, self.plays.contains(&key)));
        }
        Ok(placed)
    }

    /// The collision of the static `setup` names, in its frame: its polygons, each its corners.
    #[cfg(test)]
    pub(crate) fn collision_of(&self, setup: DataId) -> Option<Vec<Vec<Vec3>>> {
        let (&(object, scale), _) = self.setups.iter().find(|(_, &s)| s == setup)?;
        let c = self
            .models
            .get(&object)?
            .as_ref()
            .ok()?
            .collision
            .as_ref()?;
        #[allow(clippy::cast_precision_loss)]
        let k = scale.map(|v| v as f32 / 1000.0);
        Some(
            c.rings
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|&i| {
                            let p = c.points[usize::from(i)];
                            Vec3::new(p.x * k[0], p.y * k[1], p.z * k[2])
                        })
                        .collect()
                })
                .collect(),
        )
    }
}

/// A placed static's point, the converted square it lies on, and where it lies in AC2's world.
type OnGround = (Point, (usize, usize), (f64, f64));

/// The ground under a world point, as [`place_statics`] asks for it: AC2's (AC2 meters), the
/// converted world's (its meters, rounded heights), whether the converted square under it has a
/// water corner, and that square (the index of its south-west corner).
pub type Under = (f64, f64, bool, (usize, usize));

/// Every static AC2's landblocks place, made and placed, their heights waiting on the ground
/// ([`Standing`], [`stand`]). `skip_block` says which AC2 blocks were left out as placeholder
/// land; `omitted` the single placements a world's list leaves out, each its AC2 block and the
/// entity's index there ([`crate::ac2_world::layer::read_omit_placed`]); `under` the ground
/// under a world point (none off AC2's land).
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn place_statics(
    ac2_dir: &Path,
    ac2: &Ac2,
    skip_block: &dyn Fn(usize, usize) -> bool,
    omitted: &std::collections::BTreeSet<(u32, usize)>,
    under: &dyn Fn(f64, f64) -> Option<Under>,
    shells: &std::collections::BTreeSet<(usize, usize, usize)>,
    pictures: &mut Pictures,
    ids: &mut Ids,
    out: &mut Records,
    max_levels: usize,
) -> Result<(Statics, Standing), String> {
    let wr = world_records(ac2_dir)?;
    let mut st = Statics {
        by_block: BTreeMap::new(),
        tsv: String::new(),
        placed: 0,
        models: 0,
        left_out: BTreeMap::new(),
        footprints: Vec::new(),
        grounded_footprints: Vec::new(),
        covers: Vec::new(),
        showing_tsv: String::from("ac2_object\tx\ty\tac1_block\tshows_past_cap\tshows_on_water\n"),
        set_in: 0,
        moved: 0,
        grounded: 0,
        grounded_lower: 0,
        settled: 0,
        groups: 0,
        grouped: 0,
        too_wide: BTreeMap::new(),
        joined_tsv: String::new(),
        surfaces: BTreeMap::new(),
        surfaces_tsv: String::from("ac2_object\tac2_material\tpicture_list\tdrawn\n"),
        made: BTreeMap::new(),
        made_tsv: String::from(
            "ac2_object\tmade\tparts\tframes\tlooped\trest_from_first_frame_m\tplacements\n",
        ),
        left_tsv: String::from("ac2_object\twhy\tplacements\n"),
        clearances: BTreeMap::new(),
        effects: 0,
        mesh_effects: 0,
        effects_tsv: String::from(
            "ac2_object\tscale_milli\tac1_setup\tdraws\tsystems\temitters\tlights\tlooks\tnot_carried\tplacements\n",
        ),
        rounded: (0, 0),
        passed: (0, 0),
        shells: Vec::new(),
        solids: Vec::new(),
        collisions: BTreeMap::new(),
        shared: effects::Shared::default(),
        details: BTreeMap::new(),
    };
    let mut left_of: BTreeMap<(u32, &'static str), usize> = BTreeMap::new();
    let mut models: BTreeMap<u32, Result<Model, &'static str>> = BTreeMap::new();
    // The frozen statics that play as creatures ([`plays_as_creature`]).
    let mut creatures = std::collections::BTreeSet::new();
    let mut pending: Vec<Pending> = Vec::new();
    let mut setups: BTreeMap<ModelKey, (DataId, usize)> = BTreeMap::new();
    // The objects that draw nothing but an effect, by object and scale, and their placements.
    let mut effect_setups: BTreeMap<ModelKey, Result<effects::Made, &'static str>> =
        BTreeMap::new();
    let mut effect_placed: BTreeMap<ModelKey, usize> = BTreeMap::new();
    // The drawn objects that play effects too, by object and scale.
    let mut mesh_effects: BTreeMap<ModelKey, effects::Played> = BTreeMap::new();
    let mut shared = effects::Shared::default();
    let skip = |st: &mut Statics, why: &'static str| *st.left_out.entry(why).or_insert(0) += 1;
    for bx in 0..255usize {
        for by in 0..255usize {
            #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
            let Some(info): Option<Ac2Info> = wr.landblock_info(bx as i32, by as i32) else {
                continue;
            };
            for (index, e) in info.entities.entities.iter().enumerate() {
                if !e.kind.is_some_and(|k| DRAWN_KINDS.contains(&k)) {
                    skip(&mut st, NOT_DRAWN_KIND);
                    *left_of
                        .entry((e.object.unwrap_or(0), NOT_DRAWN_KIND))
                        .or_default() += 1;
                    continue;
                }
                let (Some(object), Some(offset)) = (e.object, e.offset.as_ref()) else {
                    skip(&mut st, NO_PLACE);
                    *left_of
                        .entry((e.object.unwrap_or(0), NO_PLACE))
                        .or_default() += 1;
                    continue;
                };
                if skip_block(bx, by) {
                    skip(&mut st, ON_PLACEHOLDER);
                    *left_of.entry((object, ON_PLACEHOLDER)).or_default() += 1;
                    continue;
                }
                #[allow(clippy::cast_possible_truncation)]
                if omitted.contains(&(((bx as u32) << 8) | by as u32, index)) {
                    skip(&mut st, BY_THE_LIST);
                    *left_of.entry((object, BY_THE_LIST)).or_default() += 1;
                    continue;
                }
                let scale = e
                    .scale
                    .unwrap_or(auberean_primitives::Vec3::new(1.0, 1.0, 1.0));
                if let std::collections::btree_map::Entry::Vacant(slot) = models.entry(object) {
                    let mut m =
                        make_model(&wr, ac2, object, false, pictures, ids, out, max_levels)?;
                    // One whose idle bends it is frozen ([`make_frozen`]).
                    if matches!(m, Err(why) if why == MOVES_BENDING) {
                        m = make_frozen(&wr, ac2, object, pictures, ids, out, max_levels)?;
                        if m.is_ok() && plays_as_creature(&wr, object) {
                            creatures.insert(object);
                        }
                    }
                    slot.insert(m);
                }
                let model = match models.get(&object) {
                    Some(Ok(model)) => model,
                    Some(Err(why)) if *why == DRAWS_NOTHING || *why == NO_MESH => {
                        // It may still play an effect: its particles as AC1 emitters.
                        let key = (object, milli(scale));
                        if let std::collections::btree_map::Entry::Vacant(slot) =
                            effect_setups.entry(key)
                        {
                            slot.insert(effects::effect_setup(
                                &wr,
                                ac2,
                                object,
                                scale,
                                &mut shared,
                                ids,
                                out,
                            )?);
                        }
                        let made = match effect_setups.get(&key) {
                            Some(Ok(made)) => made,
                            Some(Err(not)) => {
                                skip(&mut st, not);
                                *left_of.entry((object, not)).or_default() += 1;
                                continue;
                            }
                            None => unreachable!("made above"),
                        };
                        let o = offset.frame.origin;
                        let (wx, wy) = (
                            bx as f64 * AC2_BLOCK + f64::from(o.x),
                            by as f64 * AC2_BLOCK + f64::from(o.y),
                        );
                        let Some((block, (lx, ly))) = ac1_place(wx, wy) else {
                            skip(&mut st, OUTSIDE_AC1);
                            *left_of.entry((object, OUTSIDE_AC1)).or_default() += 1;
                            continue;
                        };
                        // Its height waits on what it stands with.
                        let r = offset.frame.rotation;
                        let oz = f64::from(o.z);
                        let list = st.by_block.entry(block).or_default();
                        pending.push(Pending {
                            slot: Slot::Static(block, list.len()),
                            solid: None,
                            oz,
                            object,
                            at: (wx, wy),
                            block,
                            buried: Vec::new(),
                            buried_at: Vec::new(),
                            at_origin: under(wx, wy).map(|u| (u.1 - u.0, u.2)),
                            feet: None,
                            piece: joined::Piece {
                                lo: [wx, wy, oz],
                                hi: [wx, wy, oz],
                                joins: true,
                            },
                            shape: None,
                        });
                        #[allow(clippy::cast_possible_truncation)]
                        list.push(ObjectEntry {
                            id: made.setup,
                            frame: Frame::new(
                                Vec3::new(lx as f32, ly as f32, 0.0),
                                Quat {
                                    w: r.w,
                                    x: r.x,
                                    y: r.y,
                                    z: r.z,
                                },
                            ),
                        });
                        *effect_placed.entry(key).or_default() += 1;
                        st.placed += 1;
                        st.effects += 1;
                        continue;
                    }
                    Some(Err(why)) => {
                        skip(&mut st, why);
                        *left_of.entry((object, why)).or_default() += 1;
                        continue;
                    }
                    None => unreachable!("made above"),
                };
                // A frozen creature standing on AC2's ground is left for the world's own creatures;
                // one standing on something else is a statue on its pedestal.
                if creatures.contains(&object) {
                    let o = offset.frame.origin;
                    let (wx, wy) = (
                        bx as f64 * AC2_BLOCK + f64::from(o.x),
                        by as f64 * AC2_BLOCK + f64::from(o.y),
                    );
                    let lowest = f64::from(o.z) + f64::from(model.lo.z * scale.z);
                    if under(wx, wy).is_some_and(|u| lowest - u.0 <= grounded::HIGHEST) {
                        skip(&mut st, A_CREATURE);
                        *left_of.entry((object, A_CREATURE)).or_default() += 1;
                        continue;
                    }
                }
                // A moving static turns its parts whole only at a scale the same along each axis.
                let even = (scale.x - scale.y).abs() < 1e-3 && (scale.x - scale.z).abs() < 1e-3;
                if model.frames.is_some() && !(even && scale.x > 0.0) {
                    skip(&mut st, MOVES_UNEVEN);
                    *left_of.entry((object, MOVES_UNEVEN)).or_default() += 1;
                    continue;
                }
                let footprint = footprint_of(model, scale, offset.frame.rotation);
                let key = (object, milli(scale));
                if let std::collections::btree_map::Entry::Vacant(slot) = setups.entry(key) {
                    // What it plays as well as what it draws: a brazier's flame, a torch's.
                    let played =
                        effects::effects_of(&wr, ac2, object, scale, &mut shared, ids, out)?.ok();
                    let setup = setup_playing(model, key.1, 0.0, played.as_ref(), ids, out)?;
                    if let Some(p) = played {
                        mesh_effects.insert(key, p);
                    }
                    slot.insert((setup, 0));
                }
                let m = setups.get_mut(&key).expect("made above");
                let o = offset.frame.origin;
                let (wx, wy) = (
                    bx as f64 * AC2_BLOCK + f64::from(o.x),
                    by as f64 * AC2_BLOCK + f64::from(o.y),
                );
                let Some((block, (lx, ly))) = ac1_place(wx, wy) else {
                    skip(&mut st, OUTSIDE_AC1);
                    *left_of.entry((object, OUTSIDE_AC1)).or_default() += 1;
                    continue;
                };
                let r = offset.frame.rotation;
                let turn = Mat4::from_parts(
                    auberean_primitives::Vec3::new(0.0, 0.0, 0.0),
                    r,
                    auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
                );
                let oz = f64::from(o.z);
                let mut lo = [wx, wy, oz];
                let mut hi = lo;
                // Each point with the converted square it lies on and where it lies (x, y).
                let points: Vec<OnGround> = model
                    .verts
                    .iter()
                    .filter_map(|v| {
                        let p = turn.point(auberean_primitives::Vec3::new(
                            v.x * scale.x,
                            v.y * scale.y,
                            v.z * scale.z,
                        ));
                        let (x, y) = (wx + f64::from(p.x), wy + f64::from(p.y));
                        let z = oz + f64::from(p.z);
                        for (k, c) in [x, y, z].into_iter().enumerate() {
                            lo[k] = lo[k].min(c);
                            hi[k] = hi[k].max(c);
                        }
                        let (ac2_ground, converted, wet, square) = under(x, y)?;
                        let p = Point {
                            z,
                            ac2: ac2_ground,
                            converted,
                            wet,
                        };
                        Some((p, square, (x, y)))
                    })
                    .collect();
                let (buried_points, buried_at): (Vec<_>, Vec<_>) = points
                    .iter()
                    .filter(|(p, ..)| p.buried())
                    .map(|&(p, square, at)| ((p, square), at))
                    .unzip();
                // A static sitting on AC2's ground stands on its feet ([`grounded`]).
                let bare: Vec<Point> = points.iter().map(|(p, ..)| *p).collect();
                let feet = grounded::sits(&bare, (hi[0] - lo[0]).max(hi[1] - lo[1]))
                    .filter(|_| !shells.contains(&(bx, by, index)))
                    .map(|l| {
                        points
                            .iter()
                            .filter(|(p, ..)| grounded::is_foot(p, l))
                            .map(|&(p, _, at)| (p, at))
                            .collect::<Vec<_>>()
                    });
                let stands = feet.is_some();
                let at_origin = under(wx, wy).map(|u| (u.1 - u.0, u.2));
                // Its height waits on what it stands with.
                #[allow(clippy::cast_possible_truncation)]
                let entry = ObjectEntry {
                    id: m.0,
                    frame: Frame::new(
                        Vec3::new(lx as f32, ly as f32, 0.0),
                        Quat {
                            w: r.w,
                            x: r.x,
                            y: r.y,
                            z: r.z,
                        },
                    ),
                };
                let solid = model.collision.as_ref().map(|_| st.solids.len());
                if let Some(c) = &model.collision {
                    st.collisions.entry(object).or_insert_with(|| c.clone());
                    #[allow(clippy::cast_precision_loss)]
                    st.solids.push(Solid {
                        object,
                        scale: Vec3::new(
                            key.1[0] as f32 / 1000.0,
                            key.1[1] as f32 / 1000.0,
                            key.1[2] as f32 / 1000.0,
                        ),
                        block,
                        frame: entry.frame,
                        world: (wx, wy, f64::from(entry.frame.origin.z)),
                        shell: shells.contains(&(bx, by, index)),
                        ac2: (bx, by, index),
                    });
                }
                let slot = if shells.contains(&(bx, by, index)) {
                    Slot::Shell(st.shells.len())
                } else {
                    Slot::Static(block, st.by_block.get(&block).map_or(0, Vec::len))
                };
                pending.push(Pending {
                    slot,
                    solid,
                    oz,
                    object,
                    at: (wx, wy),
                    block,
                    buried: buried_points,
                    buried_at,
                    at_origin,
                    feet,
                    piece: joined::Piece {
                        lo,
                        hi,
                        joins: model.made != MADE_AT_REST
                            && (hi[0] - lo[0]).max(hi[1] - lo[1]) <= joined::WIDEST,
                    },
                    shape: Some((scale, r)),
                });
                if shells.contains(&(bx, by, index)) {
                    st.shells.push(Shell {
                        ac2: (bx, by, index),
                        block,
                        frame: entry.frame,
                        ac2_at: (wx, wy, f64::from(o.z)),
                        scale: key.1,
                        parts: model.parts.clone(),
                        collision: model.collision.clone(),
                    });
                } else {
                    if let std::collections::btree_map::Entry::Vacant(slot) =
                        st.clearances.entry(entry.id.raw())
                    {
                        let lookup = |id: u32| {
                            auberean_world::place::PlaceRecords::entity(
                                &wr,
                                auberean_primitives::DataId(id),
                            )
                        };
                        let kept = auberean_world::scenery::KeptClear::of_entity(
                            offset.frame.origin,
                            offset.frame.rotation,
                            Some(&e.total_properties(&lookup)),
                        )
                        .layer();
                        if !kept.boxes.is_empty() || !kept.cylinders.is_empty() {
                            slot.insert(dereth_scenery::layer::Clearance {
                                boxes: kept.boxes,
                                cylinders: kept.cylinders,
                            });
                        }
                    }
                    st.by_block.entry(block).or_default().push(entry);
                }
                let on_ground = (
                    wx + footprint.0,
                    wy + footprint.1,
                    wx + footprint.2,
                    wy + footprint.3,
                );
                st.footprints.push(on_ground);
                if stands {
                    st.grounded_footprints.push(on_ground);
                }
                m.1 += 1;
                st.placed += 1;
            }
        }
    }
    let _ = writeln!(
        st.tsv,
        "ac2_object\tscale_milli\tac1_setup\tparts\ttriangles\tphysics_polygons\tcollision_kept_m\tcylinders\tspheres\tplacements"
    );
    st.models = models.values().filter(|m| m.is_ok()).count();
    for ((object, s), n) in &effect_placed {
        let Some(Ok(m)) = effect_setups.get(&(*object, *s)) else {
            continue;
        };
        let _ = writeln!(
            st.effects_tsv,
            "{object:08X}\t{},{},{}\t{:08X}\tnothing\t{}\t{}\t{}\t{}\t{}\t{n}",
            s[0],
            s[1],
            s[2],
            m.setup.raw(),
            m.systems,
            m.emitters,
            m.lights,
            m.look,
            m.lost,
        );
    }
    for (key, p) in &mesh_effects {
        let Some((setup, n)) = setups.get(key) else {
            continue;
        };
        st.mesh_effects += n;
        let s = key.1;
        let _ = writeln!(
            st.effects_tsv,
            "{:08X}\t{},{},{}\t{:08X}\tdrawn\t{}\t{}\t{}\t{}\t{}\t{n}",
            key.0,
            s[0],
            s[1],
            s[2],
            setup.raw(),
            p.systems,
            p.emitters,
            p.lights.len(),
            p.look,
            p.lost,
        );
    }
    for ((object, why), n) in &left_of {
        let _ = writeln!(st.left_tsv, "{object:08X}\t{why}\t{n}");
    }
    let mut placed_of: BTreeMap<u32, usize> = BTreeMap::new();
    for ((object, _), (_, placements)) in &setups {
        *placed_of.entry(*object).or_default() += placements;
    }
    for (object, placements) in &placed_of {
        let Some(Ok(m)) = models.get(object) else {
            continue;
        };
        let e = st.made.entry(m.made).or_default();
        e.0 += 1;
        e.1 += placements;
        if m.passed {
            st.passed.0 += 1;
            st.passed.1 += placements;
        }
        if m.made != MADE_STILL {
            let _ = writeln!(
                st.made_tsv,
                "{object:08X}\t{}\t{}\t{}\t{}\t{:.3}\t{placements}",
                m.made,
                m.parts.len(),
                m.frames.as_ref().map_or(0, Vec::len),
                m.looped,
                m.off,
            );
        }
        let ways: std::collections::BTreeSet<&'static str> = m.shown.iter().map(|s| s.2).collect();
        for way in ways {
            let e = st.surfaces.entry(way).or_default();
            e.0 += 1;
            e.1 += placements;
        }
        for (mi, list, way) in &m.shown {
            if *way != Shown::OWN_PICTURE {
                let _ = writeln!(st.surfaces_tsv, "{object:08X}\t{mi:08X}\t{list:08X}\t{way}");
            }
        }
        // A placed model's surfaces, a building's shell's among them, are its own: no other
        // model draws with them.
        st.details
            .extend(m.details.iter().map(|(s, &d)| (s.raw(), d)));
    }
    for ((object, s), (setup, placements)) in &setups {
        let Some(Ok(m)) = models.get(object) else {
            continue;
        };
        let rounds = if m.collision.is_none() {
            (m.rounds.cylinders.len(), m.rounds.spheres.len())
        } else {
            (0, 0)
        };
        if rounds != (0, 0) {
            st.rounded.0 += 1;
            st.rounded.1 += placements;
        }
        let _ = writeln!(
            st.tsv,
            "{object:08X}\t{},{},{}\t{:08X}\t{}\t{}\t{}\t{:.2}\t{}\t{}\t{placements}",
            s[0],
            s[1],
            s[2],
            setup.raw(),
            m.parts.len(),
            m.triangles,
            m.physics,
            m.kept,
            rounds.0,
            rounds.1,
        );
    }
    st.shared = shared;
    Ok((st, Standing { pending, models }))
}

/// The placements' heights, waiting on the ground they are set into: [`stand`] takes them from
/// it once the land under them is final.
pub struct Standing {
    pending: Vec<Pending>,
    models: BTreeMap<u32, Result<Model, &'static str>>,
}

/// Stand every placement `standing` holds on the ground `under` gives (the converted ground as
/// it is now: the land under the statics may have changed since they were placed), with the ones
/// it stands against ([`joined`]), and cover what of them shows ([`buried::cover`]).
pub fn stand(st: &mut Statics, mut standing: Standing, under: &dyn Fn(f64, f64) -> Option<Under>) {
    for p in &mut standing.pending {
        for ((point, _), &(x, y)) in p.buried.iter_mut().zip(&p.buried_at) {
            if let Some(u) = under(x, y) {
                point.converted = u.1;
            }
        }
        if p.at_origin.is_some() {
            p.at_origin = under(p.at.0, p.at.1).map(|u| (u.1 - u.0, u.2));
        }
        for (point, (x, y)) in p.feet.iter_mut().flatten() {
            if let Some(u) = under(*x, *y) {
                point.converted = u.1;
            }
        }
    }
    stand_together(st, &standing.pending, &standing.models);
}

/// A placement's vertices in AC2's world: a static's every vertex as it is placed, an effect's
/// origin alone.
fn world_points(p: &Pending, models: &BTreeMap<u32, Result<Model, &'static str>>) -> Vec<[f64; 3]> {
    let o = [p.at.0, p.at.1, p.oz];
    let (Some((scale, r)), Some(Ok(m))) = (p.shape, models.get(&p.object)) else {
        return vec![o];
    };
    let turn = Mat4::from_parts(
        auberean_primitives::Vec3::new(0.0, 0.0, 0.0),
        r,
        auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
    );
    m.verts
        .iter()
        .map(|v| {
            let q = turn.point(auberean_primitives::Vec3::new(
                v.x * scale.x,
                v.y * scale.y,
                v.z * scale.z,
            ));
            [
                o[0] + f64::from(q.x),
                o[1] + f64::from(q.y),
                o[2] + f64::from(q.z),
            ]
        })
        .collect()
}

/// Whether any of `points` (AC2's world) lies within placement `p`'s own box as it is placed,
/// give or take [`joined::MARGIN`]; never for an effect alone, which has no box.
fn within(
    p: &Pending,
    models: &BTreeMap<u32, Result<Model, &'static str>>,
    points: &[[f64; 3]],
) -> bool {
    let (Some((scale, r)), Some(Ok(m))) = (p.shape, models.get(&p.object)) else {
        return false;
    };
    let turn = Mat4::from_parts(
        auberean_primitives::Vec3::new(0.0, 0.0, 0.0),
        r,
        auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
    );
    let (lo, hi) = (m.lo, m.hi);
    let k = [f64::from(scale.x), f64::from(scale.y), f64::from(scale.z)];
    let b = [
        [f64::from(lo.x) * k[0], f64::from(hi.x) * k[0]],
        [f64::from(lo.y) * k[1], f64::from(hi.y) * k[1]],
        [f64::from(lo.z) * k[2], f64::from(hi.z) * k[2]],
    ];
    points.iter().any(|q| {
        #[allow(clippy::cast_possible_truncation)]
        let l = turn.rigid_preimage(auberean_primitives::Vec3::new(
            (q[0] - p.at.0) as f32,
            (q[1] - p.at.1) as f32,
            (q[2] - p.oz) as f32,
        ));
        [l.x, l.y, l.z].into_iter().zip(b).all(|(c, [a, z])| {
            let c = f64::from(c);
            c >= a.min(z) - joined::MARGIN && c <= a.max(z) + joined::MARGIN
        })
    })
}

/// Raise or lower every placement with the ones it stands against ([`joined`]), cover what of
/// them shows ([`buried::cover`]), and list the groups.
fn stand_together(
    st: &mut Statics,
    pending: &[Pending],
    models: &BTreeMap<u32, Result<Model, &'static str>>,
) {
    let pieces: Vec<joined::Piece> = pending.iter().map(|p| p.piece).collect();
    for p in pending {
        if (p.piece.hi[0] - p.piece.lo[0]).max(p.piece.hi[1] - p.piece.lo[1]) > joined::WIDEST {
            *st.too_wide.entry(p.object).or_default() += 1;
        }
    }
    let group = joined::groups(&pieces, &mut |a, b| {
        let (pa, pb) = (&pending[a], &pending[b]);
        if pa.shape.is_none() && pb.shape.is_none() {
            return false;
        }
        within(pa, models, &world_points(pb, models))
            || within(pb, models, &world_points(pa, models))
    });
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, g) in group.iter().enumerate() {
        members.entry(*g).or_default().push(i);
    }
    let mut z = vec![0.0f64; pending.len()];
    let mut lines: Vec<(f64, usize, String)> = Vec::new();
    for (&first, list) in &members {
        let of: Vec<Member> = list.iter().map(|&i| pending[i].member()).collect();
        let refs: Vec<&Member> = of.iter().collect();
        let shift = joined::shift(&refs);
        let set_in = list.iter().any(|&i| !pending[i].buried.is_empty());
        let mut shifts = group_shifts(pending, list, shift);
        // What of the group is placed by where it is set into the ground settles, together, where
        // the converted ground sags under it ([`buried::settle`]).
        let set: Vec<usize> = (0..list.len())
            .filter(|&k| pending[list[k]].feet.is_none() && pending[list[k]].shape.is_some())
            .collect();
        let points: Vec<(Point, f64)> = set
            .iter()
            .filter_map(|&k| Some((&pending[list[k]], shifts[k]?)))
            .flat_map(|(p, s)| p.buried.iter().map(move |b| (b.0, s)))
            .collect();
        let down = buried::settle(&points);
        if down > 0.0 {
            for &k in &set {
                if let Some(s) = shifts[k].as_mut() {
                    *s -= down;
                    st.settled += 1;
                }
            }
        }
        for (&i, s) in list.iter().zip(&shifts) {
            let p = &pending[i];
            z[i] = s.map_or_else(|| crate::ac2_world::table::lower(p.oz), |s| p.oz + s);
        }
        if list.len() > 1 {
            st.groups += 1;
            st.grouped += list.len();
            // How far each piece moves from where its own ground alone stood it: the spread is
            // how far apart they would have stood.
            let moved: Vec<f64> = list.iter().map(|&i| z[i] - pending[i].own()).collect();
            let lo = moved.iter().copied().fold(f64::MAX, f64::min);
            let hi = moved.iter().copied().fold(f64::MIN, f64::max);
            let most = moved.iter().copied().fold(0.0f64, |a, m| a.max(m.abs()));
            let (mut w, mut e) = ([f64::MAX; 3], [f64::MIN; 3]);
            for &i in list {
                for k in 0..3 {
                    w[k] = w[k].min(pending[i].piece.lo[k]);
                    e[k] = e[k].max(pending[i].piece.hi[k]);
                }
            }
            let mut objects: Vec<u32> = list.iter().map(|&i| pending[i].object).collect();
            objects.sort_unstable();
            objects.dedup();
            let named: Vec<String> = objects.iter().take(8).map(|o| format!("{o:08X}")).collect();
            let more = objects.len().saturating_sub(8);
            let p = &pending[first];
            lines.push((
                hi - lo,
                first,
                format!(
                    "{:02X}{:02X}\t{:.1}\t{:.1}\t{}\t{}{}\t{:.1}\t{:.1}\t{:.2}\t{:.2}\t{}\n",
                    p.block.0,
                    p.block.1,
                    p.at.0,
                    p.at.1,
                    list.len(),
                    named.join(","),
                    if more > 0 {
                        format!(",+{more}")
                    } else {
                        String::new()
                    },
                    (e[0] - w[0]).max(e[1] - w[1]),
                    e[2] - w[2],
                    hi - lo,
                    most,
                    shift.map_or_else(|| "lowered".to_owned(), |s| format!("{s:.2}")),
                ),
            ));
        }
        for (&i, &shift) in list.iter().zip(&shifts) {
            let p = &pending[i];
            if p.shape.is_none() {
                continue;
            }
            if p.feet.is_some() {
                st.grounded += 1;
                st.grounded_lower +=
                    usize::from(shift.is_some_and(|s| p.own() - (p.oz + s) > 0.05));
            }
            if set_in {
                st.set_in += 1;
                st.moved += usize::from(
                    p.at_origin
                        .zip(shift)
                        .is_some_and(|(o, s)| (o.0 - s).abs() > 0.5),
                );
            }
            let Some(s) = shift else {
                continue;
            };
            let c = buried::cover(&p.buried, s);
            if c.past_cap > 0.0 || c.wet > 0.0 {
                let _ = writeln!(
                    st.showing_tsv,
                    "{:08X}\t{:.1}\t{:.1}\t{:02X}{:02X}\t{:.2}\t{:.2}",
                    p.object, p.at.0, p.at.1, p.block.0, p.block.1, c.past_cap, c.wet
                );
            }
            st.covers.push(c);
        }
    }
    #[allow(clippy::cast_possible_truncation)]
    for (i, p) in pending.iter().enumerate() {
        let h = z[i] as f32;
        match p.slot {
            Slot::Static(block, n) => {
                if let Some(e) = st.by_block.get_mut(&block).and_then(|l| l.get_mut(n)) {
                    e.frame.origin.z = h;
                }
            }
            Slot::Shell(n) => st.shells[n].frame.origin.z = h,
        }
        if let Some(k) = p.solid {
            st.solids[k].frame.origin.z = h;
            st.solids[k].world.2 = f64::from(h);
        }
    }
    lines.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    st.joined_tsv = String::from(
        "ac1_block\tx\ty\tpieces\tac2_objects\twidth_m\theight_m\tspread_m\tmoved_most_m\tshift_m\n",
    );
    for (_, _, l) in lines {
        st.joined_tsv.push_str(&l);
    }
}

/// How far each of a group's pieces (`list`, of `pending`) moves from its AC2 height, the group
/// moving by `shift` ([`joined::shift`]; `None`: lowered as the sea is). A piece standing on AC2's
/// ground stands on its own feet ([`grounded`]); with any in the group, the others move with the
/// pieces in it set into the ground when there are any, else with the nearest piece standing on
/// the ground.
fn group_shifts(pending: &[Pending], list: &[usize], shift: Option<f64>) -> Vec<Option<f64>> {
    let own = |p: &Pending| {
        let feet: Vec<Point> = p.feet.iter().flatten().map(|f| f.0).collect();
        grounded::shift(&feet, p.own() - p.oz)
    };
    let on_ground: Vec<(usize, Option<f64>)> = list
        .iter()
        .filter(|&&i| pending[i].feet.is_some())
        .map(|&i| (i, own(&pending[i])))
        .collect();
    if on_ground.is_empty() {
        return vec![shift; list.len()];
    }
    let rest: Vec<usize> = list
        .iter()
        .copied()
        .filter(|&i| pending[i].feet.is_none())
        .collect();
    let set_in = if rest.iter().any(|&i| !pending[i].buried.is_empty()) {
        let of: Vec<Member> = rest.iter().map(|&i| pending[i].member()).collect();
        Some(joined::shift(&of.iter().collect::<Vec<_>>()))
    } else {
        None
    };
    list.iter()
        .map(|&i| {
            if let Some(&(_, s)) = on_ground.iter().find(|g| g.0 == i) {
                return s;
            }
            if let Some(s) = set_in {
                return s;
            }
            let p = &pending[i];
            let d = |j: usize| {
                dereth_primitives::num::math::hypot(
                    pending[j].at.0 - p.at.0,
                    pending[j].at.1 - p.at.1,
                )
            };
            on_ground
                .iter()
                .min_by(|a, b| d(a.0).total_cmp(&d(b.0)).then(a.0.cmp(&b.0)))
                .and_then(|g| g.1)
        })
        .collect()
}

/// A model's box on the ground about its origin, at `scale` and turned by `rotation`: west, south,
/// east, north, meters. A model with no corners (a mover none of whose frames place a part) covers
/// its origin alone.
fn footprint_of(
    m: &Model,
    scale: auberean_primitives::Vec3,
    rotation: auberean_primitives::Quat,
) -> (f64, f64, f64, f64) {
    let turn = Mat4::from_parts(
        auberean_primitives::Vec3::new(0.0, 0.0, 0.0),
        rotation,
        auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
    );
    // What only collides covers its origin alone, however far its collision reaches.
    if m.parts.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in [
        (m.lo.x, m.lo.y),
        (m.hi.x, m.lo.y),
        (m.lo.x, m.hi.y),
        (m.hi.x, m.hi.y),
    ] {
        let p = turn.point(auberean_primitives::Vec3::new(
            x * scale.x,
            y * scale.y,
            0.0,
        ));
        let (px, py) = (f64::from(p.x), f64::from(p.y));
        b = (b.0.min(px), b.1.min(py), b.2.max(px), b.3.max(py));
    }
    b
}

/// A piece's triangles joined into AC1's larger flat polygons, the shape unchanged
/// ([`crate::ac2_world::polys`]): its drawn polygons by surface and sides, its physics polygons over its
/// vertices welded by place (physics reads only where the corners are).
fn join_piece(piece: &mut Piece) {
    let pos: Vec<[f64; 3]> = piece
        .vertices
        .iter()
        .map(|v| {
            [
                f64::from(v.position.x),
                f64::from(v.position.y),
                f64::from(v.position.z),
            ]
        })
        .collect();
    // A leaf AC2 gives its own back is drawn from each side once, and a copy of a face is left
    // out ([`crate::ac2_world::polys::unfought`]).
    let sides = crate::ac2_world::polys::unfought(
        &piece
            .polygons
            .iter()
            .map(|p| (p.pos_surface, p.sides_type, p.vertex_ids.as_slice()))
            .collect::<Vec<_>>(),
        &pos,
    );
    let drawn: Vec<((u16, i32), Vec<u16>)> = piece
        .polygons
        .iter()
        .zip(sides)
        .filter_map(|(p, s)| s.map(|s| ((p.pos_surface, s), p.vertex_ids.clone())))
        .collect();
    // Joined, and once more for faces only the joins make alike (a leaf's back cut into other
    // triangles than its front).
    let uv: Vec<[f64; 2]> = piece
        .vertices
        .iter()
        .map(|v| {
            v.uvs
                .first()
                .map_or([0.0, 0.0], |&(u, w)| [f64::from(u), f64::from(w)])
        })
        .collect();
    let joined = crate::ac2_world::polys::join_drawn(&drawn, &pos, &uv);
    let sides = crate::ac2_world::polys::unfought(
        &joined
            .iter()
            .map(|((surface, sides), ring)| (*surface, *sides, ring.as_slice()))
            .collect::<Vec<_>>(),
        &pos,
    );
    piece.polygons = joined
        .into_iter()
        .zip(sides)
        .filter_map(|(((surface, _), ring), s)| s.map(|s| ((surface, s), ring)))
        .enumerate()
        .map(|(k, ((surface, sides), ring))| {
            let n = ring.len();
            Polygon {
                poly_id: i16::try_from(k).unwrap_or(i16::MAX),
                num_pts: u8::try_from(n).unwrap_or(u8::MAX),
                stippling: 1,
                sides_type: sides,
                pos_surface: surface,
                neg_surface: surface,
                vertex_ids: ring,
                pos_uv_indices: Some(vec![0; n]),
                neg_uv_indices: (sides == 1).then(|| vec![0; n]),
            }
        })
        .collect();
    let mut first: BTreeMap<[u32; 3], u16> = BTreeMap::new();
    let weld: Vec<u16> = pos
        .iter()
        .enumerate()
        .map(|(i, p)| {
            #[allow(clippy::cast_possible_truncation)]
            let key = p.map(|v| (v as f32).to_bits());
            *first
                .entry(key)
                .or_insert(u16::try_from(i).unwrap_or(u16::MAX))
        })
        .collect();
    let physics: Vec<(u8, Vec<u16>)> = piece
        .physics
        .iter()
        .map(|p| {
            (
                0,
                p.vertex_ids.iter().map(|&i| weld[usize::from(i)]).collect(),
            )
        })
        .collect();
    piece.physics = crate::ac2_world::polys::join_flat(&physics, &pos)
        .into_iter()
        .enumerate()
        .map(|(k, (_, ring))| Polygon {
            poly_id: i16::try_from(k).unwrap_or(i16::MAX),
            num_pts: u8::try_from(ring.len()).unwrap_or(u8::MAX),
            // No texture coordinates on a physics polygon.
            stippling: 4,
            sides_type: 0,
            pos_surface: 0,
            neg_surface: 0,
            vertex_ids: ring,
            pos_uv_indices: None,
            neg_uv_indices: None,
        })
        .collect();
    // Only the vertices a polygon names are kept: a mesh's array holds its coarser levels' too.
    let mut used = vec![false; piece.vertices.len()];
    for p in piece.polygons.iter().chain(&piece.physics) {
        for &i in &p.vertex_ids {
            used[usize::from(i)] = true;
        }
    }
    let mut new_id = vec![0u16; used.len()];
    let mut kept = Vec::with_capacity(used.len());
    for (i, v) in piece.vertices.iter().enumerate() {
        if used[i] {
            new_id[i] = u16::try_from(kept.len()).unwrap_or(u16::MAX);
            let mut v = v.clone();
            v.id = i16::try_from(kept.len()).unwrap_or(i16::MAX);
            kept.push(v);
        }
    }
    piece.vertices = kept;
    for p in piece.polygons.iter_mut().chain(piece.physics.iter_mut()) {
        for i in &mut p.vertex_ids {
            *i = new_id[usize::from(*i)];
        }
    }
}

/// One model's geometry being gathered: vertices, drawn polygons and physics polygons.
#[derive(Default)]
struct Piece {
    vertices: Vec<SwVertex>,
    polygons: Vec<Polygon>,
    physics: Vec<Polygon>,
    /// Surfaces by the converter's id, in the order first used.
    surfaces: Vec<DataId>,
}

impl Piece {
    fn surface(&mut self, id: DataId) -> u16 {
        let k = self
            .surfaces
            .iter()
            .position(|s| *s == id)
            .unwrap_or_else(|| {
                self.surfaces.push(id);
                self.surfaces.len() - 1
            });
        u16::try_from(k).unwrap_or(0)
    }
}

/// Where a model hands over to a coarser level: where any of its meshes does, nearest first (all
/// but alike taken as one), for a model of at most `levels` levels in all (one: none).
fn hand_overs(from: impl Iterator<Item = f64>, levels: usize) -> Vec<f64> {
    let mut steps: Vec<f64> = from.collect();
    steps.sort_by(f64::total_cmp);
    steps.dedup_by(|b, a| *b - *a <= 0.02 * *b);
    steps.truncate(levels.clamp(1, MAX_LEVELS) - 1);
    steps
}

/// Why a placement's object is not made: no mesh of it draws (none is in the data, or none
/// has a polygon drawn, or every one is past the vertex limit).
pub const DRAWS_NOTHING: &str = "draws nothing: no mesh of it draws";
/// Its look resolves to no mesh (an effect, or a look not read).
pub const NO_MESH: &str = "draws nothing: its look resolves to no mesh";
/// It moves, and its meshes bend as they move (weights blended over bones that move apart: a
/// flag, a curtain, a creature), which AC1's models cannot.
pub const MOVES_BENDING: &str = "moves, bending (blended weights)";
/// Left out: its idle bends it and carries it about (a creature), so no frame of it stands still.
pub const MOVES_CARRIED: &str = "moves about, bending";
/// Left out: a creature that bends as it plays (a saddled mount at its post), left for the world's
/// own creatures to stand there.
pub const A_CREATURE: &str = "a creature, left for the world's own creatures";
/// The behavior table AC2's creatures share.
const CREATURES: u32 = 0x4400_0015;

/// Whether AC2 object `object` plays as AC2's creatures do (their shared behavior table). Frozen,
/// such a static stands as a creature where it stands on AC2's ground (a saddled mount at its
/// post, left for the world's own creatures, [`A_CREATURE`]), and as a statue where it stands on
/// something else (a figure on its pedestal, kept).
fn plays_as_creature(wr: &WorldRecords, object: u32) -> bool {
    let records = CachedRecords::new(wr);
    parts_of(
        wr,
        auberean_primitives::DataId(object),
        &Mat4::IDENTITY,
        auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
    )
    .iter()
    .find_map(|p| p.played)
    .is_some_and(|played| {
        auberean_world::look::Look::of_record(&records, played.look)
            .is_ok_and(|l| l.behavior_table.0 == CREATURES)
    })
}
/// Its idle bends it (a banner, a flag): frozen in the frame of its idle nearest its rest.
pub const MADE_FROZEN: &str = "still: frozen in its idle, which bends it";
/// It moves, and a moving part grows, shrinks or shears as it moves, which AC1's frames cannot.
pub const MOVES_SCALING: &str = "moves, scaling its parts";
/// It moves, and is placed at a scale not the same along each axis, under which its parts would
/// no longer turn whole.
pub const MOVES_UNEVEN: &str = "moves, placed at an uneven scale";

/// How a made model stands: still as AC2 draws it, or moving.
pub const MADE_STILL: &str = "still: no weights, no behavior";
/// Weighted to bones but with no behavior to play: AC2 draws its meshes as stored.
pub const MADE_STORED: &str = "still: weighted, drawn as stored";
/// A behavior table whose idle moves nothing: in the pose it holds.
pub const MADE_HELD: &str = "still: its idle moves nothing";
/// A tree or plant that sways in AC2, standing at rest, as AC1's own trees do.
pub const MADE_AT_REST: &str = "still: a tree or plant at rest";
/// A swaying thing that hangs (a torch's tassel), made as its idle first holds it ([`hangs`]).
pub const MADE_HUNG: &str = "still: hanging as its idle holds it";
/// A swaying thing hangs when its idle turns a bone more than this from its default pose,
/// degrees: a tree's sway turns its bones no more than about 25 degrees, a tassel modeled
/// straight out drops through 90.
const HANGS: f32 = 45.0;
/// Rigid parts its idle moves, each an AC1 part playing the idle as the setup's animation.
pub const MADE_MOVING: &str = "moving: rigid parts, its idle as an animation";

/// The behavior table AC2's trees and plants sway by.
const SWAYING: u32 = 0x4400_0002;
/// The frames a second AC1 plays a static's animation at.
const FPS: f32 = 30.0;
/// The longest idle looked at for a loop, frames (32 s).
const MAX_FRAMES: usize = 32 * 30;
/// The shortest loop taken, frames.
const MIN_LOOP: usize = 30;
/// A transform whose every entry is within this of another's is the same (meters for its
/// translation).
const SAME: f32 = 1e-3;
/// A loop closes where both its first two frames come back within this.
const CLOSES: f32 = 2e-3;
/// A vertex wholly on one bone carries at least this share of its weight on it (the orrery's rings
/// carry a few vertices 0.998 on one bone; what is left moves them a few centimeters).
const WHOLLY: f32 = 0.99;

/// Where a part's mesh stands: its vertices carried whole by a transform, or skinned by a
/// palette and then carried.
#[derive(Clone, Debug, PartialEq)]
enum Carry {
    Whole(Mat4),
    Skinned(Vec<Mat4>, Mat4),
}

impl Carry {
    /// A vertex's position and normal (not normalized) as the part stands.
    fn vertex(
        &self,
        inf: Option<&Influences>,
        p: auberean_primitives::Vec3,
        n: auberean_primitives::Vec3,
    ) -> (auberean_primitives::Vec3, auberean_primitives::Vec3) {
        match self {
            Self::Whole(m) => (m.point(p), m.direction(n)),
            Self::Skinned(palette, m) => {
                let none = Influences::default();
                let (p, n) = skin_vertex(p, n, inf.unwrap_or(&none), palette);
                (m.point(p), m.direction(n))
            }
        }
    }

    /// The greatest difference between any entry of its transforms and `other`'s (infinite
    /// when they are not alike).
    fn differs(&self, other: &Self) -> f32 {
        let mats = |a: &Mat4, b: &Mat4| {
            let mut d = 0.0f32;
            for i in 0..4 {
                for j in 0..4 {
                    d = d.max((a.0[i][j] - b.0[i][j]).abs());
                }
            }
            d
        };
        match (self, other) {
            (Self::Whole(a), Self::Whole(b)) => mats(a, b),
            (Self::Skinned(pa, a), Self::Skinned(pb, b)) if pa.len() == pb.len() => pa
                .iter()
                .zip(pb)
                .map(|(x, y)| mats(x, y))
                .fold(mats(a, b), f32::max),
            _ => f32::INFINITY,
        }
    }
}

/// The greatest difference between two frames of parts' carries.
fn frames_differ(a: &[Carry], b: &[Carry]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.differs(y))
        .fold(0.0, f32::max)
}

/// How a placed object stands, as its parts would be made.
enum Stance {
    /// Still: each part's carry, how it was found still, and how far the pose taken stands from
    /// the idle's first frame (meters; a tree at rest, 0 for the others).
    Still(Vec<Carry>, &'static str, f32),
    /// Moving: each frame at 30 a second, each part's carry; and whether the idle comes back to
    /// its start where the frames end (else they end where it comes nearest); and how it would be
    /// frozen ([`Freeze`]).
    Moving(Vec<Vec<Carry>>, bool, Freeze),
}

/// How a moving object would be frozen when AC1 cannot play it (its meshes bend): the frame of
/// its idle nearest its rest pose, and how far its idle carries its groups' and root bones'
/// origins from where they rest, meters.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Freeze {
    nearest: usize,
    carried: f32,
}

/// The farthest an idle may carry a frozen object's groups' and root bones' origins from where
/// they rest, meters: a banner swings about where it hangs; a creature AC2 carries about moves.
const FROZEN_CARRIED: f32 = 0.05;

/// Each part group's pose with every bone at its default pose, as a body stands when nothing
/// animates it: a bone's transform is its own then its parent's, its skin the same with scales,
/// against the skeleton's rest pose; a group hangs from its parent's bone by its connection.
fn rest_poses(body: &Body) -> Vec<PartPose> {
    let mut out: Vec<PartPose> = Vec::with_capacity(body.parts.len());
    for part in &body.parts {
        let n = part.setup.bones.len();
        let parents: Vec<Option<usize>> = part
            .skeleton
            .as_ref()
            .map_or_else(|| vec![None; n], |s| s.parents.clone());
        let fill = |t: Option<&BoneTransform>, with_scale: bool| {
            t.map_or(Mat4::IDENTITY, |t| {
                let s = if with_scale {
                    t.scale
                } else {
                    auberean_primitives::Vec3::new(1.0, 1.0, 1.0)
                };
                Mat4::from_parts(t.offset, t.rotation, s)
            })
        };
        let mut bones: Vec<Mat4> = Vec::with_capacity(n);
        let mut deform: Vec<Mat4> = Vec::with_capacity(n);
        for b in 0..n {
            let t = part.default_pose.get(b);
            let (plain, scaled) = (fill(t, false), fill(t, true));
            match parents.get(b).copied().flatten() {
                Some(p) if p < b => {
                    bones.push(plain.then(&bones[p]));
                    deform.push(scaled.then(&deform[p]));
                }
                _ => {
                    bones.push(plain);
                    deform.push(scaled);
                }
            }
        }
        let palette = part
            .skeleton
            .as_ref()
            .map_or_else(|| deform.clone(), |s| s.palette(&deform));
        let world = match part.parent {
            Some((pi, bone, cp)) => out.get(pi).map_or(Mat4::IDENTITY, |parent| {
                let pb = parent.bones.get(bone).copied().unwrap_or(Mat4::IDENTITY);
                cp.then(&pb).then(&parent.world)
            }),
            None => Mat4::IDENTITY,
        };
        out.push(PartPose {
            world,
            bones,
            palette,
        });
    }
    out
}

/// Whether a swaying body hangs: its idle's first poses (`idle`) leave its groups and its root
/// bones where they stand at rest (`rest`), and turn some bone more than [`HANGS`] from its default
/// pose. A tassel modeled straight out from a torch's head is such a body; it hangs from its
/// head in the idle, and at rest would stand out sideways. A tree's sway turns its bones a little
/// about their rest; a thing AC2 carries about (a bird, a butterfly) moves its root.
fn hangs(body: &Body, rest: &[PartPose], idle: &[PartPose]) -> bool {
    let same = |a: &Mat4, b: &Mat4| Carry::Whole(*a).differs(&Carry::Whole(*b)) <= SAME;
    let mut turned = false;
    for ((part, r), i) in body.parts.iter().zip(rest).zip(idle) {
        if !same(&r.world, &i.world) {
            return false;
        }
        let parents = part.skeleton.as_ref().map(|s| s.parents.as_slice());
        for (b, (rb, ib)) in r.bones.iter().zip(&i.bones).enumerate() {
            let root = parents.is_none_or(|p| p.get(b).copied().flatten().is_none());
            if root && !same(rb, ib) {
                return false;
            }
            turned |= turn_between(rb, ib) > HANGS;
        }
    }
    turned
}

/// The angle between the turns two transforms make, degrees.
fn turn_between(a: &Mat4, b: &Mat4) -> f32 {
    let axes = [
        auberean_primitives::Vec3::new(1.0, 0.0, 0.0),
        auberean_primitives::Vec3::new(0.0, 1.0, 0.0),
        auberean_primitives::Vec3::new(0.0, 0.0, 1.0),
    ];
    let unit = |v: auberean_primitives::Vec3| {
        let n = (v.x * v.x + v.y * v.y + v.z * v.z)
            .sqrt()
            .max(f32::MIN_POSITIVE);
        auberean_primitives::Vec3::new(v.x / n, v.y / n, v.z / n)
    };
    // The trace of one turn undone by the other: 1 + 2 cos(angle).
    let trace: f32 = axes
        .iter()
        .map(|&e| {
            let (p, q) = (unit(a.direction(e)), unit(b.direction(e)));
            p.x * q.x + p.y * q.y + p.z * q.z
        })
        .sum();
    dereth_primitives::num::math::acosf(((trace - 1.0) / 2.0).clamp(-1.0, 1.0)).to_degrees()
}

/// Each part's carry in a body's poses, as AC2 poses a placed object's draws: a weighted mesh
/// skinned by its group's palette, any other carried by the bone of its place in its group's
/// setup; then the group's frame and the object's own. A part the body has no group for stands
/// as stored.
fn carries_in(parts: &[Part], weighted: &[bool], body: &Body, poses: &[PartPose]) -> Vec<Carry> {
    parts
        .iter()
        .zip(weighted)
        .map(|(p, &weighted)| {
            let Some(by) = p.played else {
                return Carry::Whole(p.transform);
            };
            let Some(pose) = body
                .parts
                .iter()
                .position(|q| q.key == by.group)
                .and_then(|at| poses.get(at))
            else {
                return Carry::Whole(p.transform);
            };
            let carry = pose.world.then(&by.object);
            if weighted {
                Carry::Skinned(pose.palette.clone(), carry)
            } else {
                let bone = pose.bones.get(by.mesh).copied().unwrap_or(Mat4::IDENTITY);
                Carry::Whole(bone.then(&carry))
            }
        })
        .collect()
}

/// How far apart two carries put a part's mesh: the greatest distance between a vertex's two
/// places, meters.
fn apart(m: &Mesh, inf: Option<&[Influences]>, a: &Carry, b: &Carry) -> f32 {
    let Some(vs) = m.vertices.attributes() else {
        return 0.0;
    };
    let zero = auberean_primitives::Vec3::new(0.0, 0.0, 0.0);
    vs.iter()
        .enumerate()
        .map(|(k, v)| {
            let i = inf.and_then(|i| i.get(k));
            let (p, _) = a.vertex(i, v.position, zero);
            let (q, _) = b.vertex(i, v.position, zero);
            ((p.x - q.x).powi(2) + (p.y - q.y).powi(2) + (p.z - q.z).powi(2)).sqrt()
        })
        .fold(0.0, f32::max)
}

/// How the object whose parts are `parts` (with their meshes) stands. With no behavior to play,
/// as stored, as AC2 draws it (a weighted mesh too); else in its body's poses: a tree or plant at
/// rest; otherwise its idle sampled 30 times a second for up to 32 s, still when nothing in it
/// moves, else moving, cut where it comes back to its start (or nearest to it).
fn stance(wr: &WorldRecords, parts: &[Part], meshes: &[Option<Mesh>]) -> Stance {
    let stored: Vec<Carry> = parts.iter().map(|p| Carry::Whole(p.transform)).collect();
    let weighted: Vec<bool> = meshes
        .iter()
        .map(|m| {
            m.as_ref()
                .is_some_and(|m| influences(&m.vertices).is_some())
        })
        .collect();
    let infs: Vec<Option<Vec<Influences>>> = meshes
        .iter()
        .map(|m| m.as_ref().and_then(|m| influences(&m.vertices)))
        .collect();
    // How far one stance stands from another, over every part.
    let distance = |a: &[Carry], b: &[Carry]| {
        meshes
            .iter()
            .zip(&infs)
            .zip(a.iter().zip(b))
            .filter_map(|((m, i), (x, y))| Some(apart(m.as_ref()?, i.as_deref(), x, y)))
            .fold(0.0, f32::max)
    };
    let Some(played) = parts.iter().find_map(|p| p.played) else {
        let how = if weighted.iter().any(|&w| w) {
            MADE_STORED
        } else {
            MADE_STILL
        };
        return Stance::Still(stored, how, 0.0);
    };
    let records = CachedRecords::new(wr);
    let Some(mut body) = Body::assemble(&records, played.look) else {
        // With no body to play it through, AC2 draws it as stored.
        return Stance::Still(stored, MADE_STORED, 0.0);
    };
    let sways = auberean_world::look::Look::of_record(&records, played.look)
        .is_ok_and(|l| l.behavior_table.0 == SWAYING);
    let idle = body.pose(&records);
    let first = carries_in(parts, &weighted, &body, &idle);
    if sways {
        let at_rest = rest_poses(&body);
        if hangs(&body, &at_rest, &idle) {
            return Stance::Still(first, MADE_HUNG, 0.0);
        }
        let rest = carries_in(parts, &weighted, &body, &at_rest);
        let off = distance(&rest, &first);
        return Stance::Still(rest, MADE_AT_REST, off);
    }
    let at_rest = rest_poses(&body);
    let mut carried = carried_from(&body, &at_rest, &idle);
    let mut frames = vec![first];
    for _ in 1..=MAX_FRAMES {
        body.advance(&records, 1.0 / FPS);
        let poses = body.pose(&records);
        carried = carried.max(carried_from(&body, &at_rest, &poses));
        frames.push(carries_in(parts, &weighted, &body, &poses));
    }
    if frames.iter().all(|f| frames_differ(f, &frames[0]) <= SAME) {
        let held = frames.swap_remove(0);
        return Stance::Still(held, MADE_HELD, 0.0);
    }
    let closes = |p: usize| {
        frames_differ(&frames[p], &frames[0]) + frames_differ(&frames[p + 1], &frames[1])
    };
    // The first frame its first two come back at; else the frame they come nearest back at (an
    // idle that jumps where it starts over, as AC2 plays it).
    let (period, looped) = match (MIN_LOOP..MAX_FRAMES - 1).find(|&p| closes(p) <= CLOSES) {
        Some(p) => (p, true),
        None => (
            (MIN_LOOP..MAX_FRAMES - 1)
                .min_by(|&a, &b| closes(a).total_cmp(&closes(b)))
                .unwrap_or(MAX_FRAMES),
            false,
        ),
    };
    frames.truncate(period);
    let rest = carries_in(parts, &weighted, &body, &at_rest);
    let nearest = (0..frames.len())
        .min_by(|&a, &b| {
            distance(&rest, &frames[a])
                .total_cmp(&distance(&rest, &frames[b]))
                .then(a.cmp(&b))
        })
        .unwrap_or(0);
    Stance::Moving(frames, looped, Freeze { nearest, carried })
}

/// How far `poses` carry a body's groups and root bones from where they stand at `rest`, meters:
/// the farthest any of their origins moves. A banner swinging about where it hangs turns its root
/// but leaves it in place.
fn carried_from(body: &Body, rest: &[PartPose], poses: &[PartPose]) -> f32 {
    let apart = |a: &Mat4, b: &Mat4| {
        let d = [0, 1, 2].map(|k| a.0[3][k] - b.0[3][k]);
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    };
    let mut most = 0.0f32;
    for ((part, r), p) in body.parts.iter().zip(rest).zip(poses) {
        most = most.max(apart(&r.world, &p.world));
        let parents = part.skeleton.as_ref().map(|s| s.parents.as_slice());
        for (b, (rb, pb)) in r.bones.iter().zip(&p.bones).enumerate() {
            if parents.is_none_or(|p| p.get(b).copied().flatten().is_none()) {
                most = most.max(apart(rb, pb));
            }
        }
    }
    most
}

/// A transform split into a scale along each of its own axes, a rotation and a translation
/// (`diag(scale) · R(rotation) · T(origin)`), when its first three rows are at right angles.
fn split_rigid(
    m: &Mat4,
) -> Option<(
    auberean_primitives::Vec3,
    auberean_primitives::Quat,
    auberean_primitives::Vec3,
)> {
    let r = &m.0;
    let len = |k: usize| (r[k][0] * r[k][0] + r[k][1] * r[k][1] + r[k][2] * r[k][2]).sqrt();
    let s = [len(0), len(1), len(2)];
    if s.iter().any(|&v| !v.is_finite() || v <= 1e-6) {
        return None;
    }
    let u: [[f32; 3]; 3] = std::array::from_fn(|k| std::array::from_fn(|j| r[k][j] / s[k]));
    let dot = |a: usize, b: usize| (0..3).map(|j| u[a][j] * u[b][j]).sum::<f32>();
    if dot(0, 1).abs() > 1e-3 || dot(0, 2).abs() > 1e-3 || dot(1, 2).abs() > 1e-3 {
        return None;
    }
    // A mirror is no rotation.
    let det = u[0][0] * (u[1][1] * u[2][2] - u[1][2] * u[2][1])
        - u[0][1] * (u[1][0] * u[2][2] - u[1][2] * u[2][0])
        + u[0][2] * (u[1][0] * u[2][1] - u[1][1] * u[2][0]);
    if det < 0.0 {
        return None;
    }
    Some((
        auberean_primitives::Vec3::new(s[0], s[1], s[2]),
        rotation_of(&u),
        auberean_primitives::Vec3::new(r[3][0], r[3][1], r[3][2]),
    ))
}

/// The unit quaternion of the rotation whose rows are `u` (a point `p` turns to `p · u`).
fn rotation_of(u: &[[f32; 3]; 3]) -> auberean_primitives::Quat {
    let trace = u[0][0] + u[1][1] + u[2][2];
    let (w, x, y, z) = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        (
            0.25 * s,
            (u[1][2] - u[2][1]) / s,
            (u[2][0] - u[0][2]) / s,
            (u[0][1] - u[1][0]) / s,
        )
    } else if u[0][0] > u[1][1] && u[0][0] > u[2][2] {
        let s = (1.0 + u[0][0] - u[1][1] - u[2][2]).sqrt() * 2.0;
        (
            (u[1][2] - u[2][1]) / s,
            0.25 * s,
            (u[1][0] + u[0][1]) / s,
            (u[2][0] + u[0][2]) / s,
        )
    } else if u[1][1] > u[2][2] {
        let s = (1.0 + u[1][1] - u[0][0] - u[2][2]).sqrt() * 2.0;
        (
            (u[2][0] - u[0][2]) / s,
            (u[1][0] + u[0][1]) / s,
            0.25 * s,
            (u[2][1] + u[1][2]) / s,
        )
    } else {
        let s = (1.0 + u[2][2] - u[0][0] - u[1][1]).sqrt() * 2.0;
        (
            (u[0][1] - u[1][0]) / s,
            (u[2][0] + u[0][2]) / s,
            (u[2][1] + u[1][2]) / s,
            0.25 * s,
        )
    };
    let n = (w * w + x * x + y * y + z * z).sqrt();
    auberean_primitives::Quat {
        w: w / n,
        x: x / n,
        y: y / n,
        z: z / n,
    }
}

/// AC2's `object` at its own size as AC1 models, or why it is not made. `as_built` makes it as its
/// records store it, as AC2 draws a frill, whatever its look plays.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_model(
    wr: &WorldRecords,
    ac2: &Ac2,
    object: u32,
    as_built: bool,
    pictures: &mut Pictures,
    ids: &mut Ids,
    out: &mut Records,
    max_levels: usize,
) -> Result<Result<Model, &'static str>, String> {
    let parts = parts_of(
        wr,
        auberean_primitives::DataId(object),
        &Mat4::IDENTITY,
        auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
    );
    if parts.is_empty() {
        return Ok(Err(NO_MESH));
    }
    let tested_at = object_scale(wr, object);
    let meshes: Vec<Option<Mesh>> = parts.iter().map(|p| wr.get::<Mesh>(p.mesh.0)).collect();
    let stance = if as_built {
        let how = if meshes
            .iter()
            .flatten()
            .any(|m| influences(&m.vertices).is_some())
        {
            MADE_STORED
        } else {
            MADE_STILL
        };
        Stance::Still(
            parts.iter().map(|p| Carry::Whole(p.transform)).collect(),
            how,
            0.0,
        )
    } else {
        stance(wr, &parts, &meshes)
    };
    let passes = players_pass(wr, object, None);
    let rounds = Rounds::of(wr, object, &meshes, tested_at);
    let rounded = rounds != Rounds::default();
    let rounds = if passes { Rounds::default() } else { rounds };
    match stance {
        Stance::Still(carries, made, off) => make_still(
            ac2, &parts, meshes, carries, made, off, tested_at, passes, rounds, rounded, pictures,
            ids, out, max_levels,
        ),
        Stance::Moving(frames, looped, _) => Ok(make_mover(
            ac2, &parts, meshes, &frames, looped, tested_at, passes, pictures, ids, out, max_levels,
        )?
        .map(|mut m| {
            m.rounds = rounds;
            m.passed |= passes && rounded;
            m
        })),
    }
}

/// A still model of `parts` (with their `meshes`) carried as `carries` say, made `made`.
#[allow(clippy::too_many_arguments)]
fn make_still(
    ac2: &Ac2,
    parts: &[Part],
    meshes: Vec<Option<Mesh>>,
    carries: Vec<Carry>,
    made: &'static str,
    off: f32,
    tested_at: auberean_primitives::Vec3,
    passes: bool,
    rounds: Rounds,
    rounded: bool,
    pictures: &mut Pictures,
    ids: &mut Ids,
    out: &mut Records,
    max_levels: usize,
) -> Result<Result<Model, &'static str>, String> {
    let inputs = parts
        .iter()
        .zip(meshes)
        .zip(carries)
        .filter_map(|((p, m), carry)| {
            Some(Input {
                m: m?,
                carry,
                only: None,
                detail: p.detail,
                look: p.look.clone(),
                physics: true,
                scale: tested_at,
            })
        })
        .collect();
    let Some(b) = build(ac2, inputs, pictures, ids, out, max_levels)? else {
        return Ok(Err(DRAWS_NOTHING));
    };
    let (lo, hi) = box_of(&b.corners, &b.collision.points);
    let mut verts = b.corners;
    verts.extend(b.collision.points.iter().copied());
    let passed = passes && (rounded || !b.collision.rings.is_empty());
    let collision = (!passes && !b.collision.rings.is_empty()).then_some(b.collision);
    let collision_part = collision
        .as_ref()
        .map(|c| collision_model(c, Vec3::new(1.0, 1.0, 1.0), ids, out))
        .transpose()?;
    Ok(Ok(Model {
        parts: b.parts,
        lo,
        hi,
        xy: reach(&verts),
        verts,
        collision,
        collision_part,
        triangles: b.triangles,
        physics: b.physics,
        kept: b.kept,
        shown: b.shown,
        details: b.details,
        made,
        off,
        frames: None,
        looped: false,
        rounds,
        passed,
    }))
}

/// AC2 object `object` frozen, where its idle bends it (a banner, a flag) and AC1 bends no model:
/// made still in the frame of its idle nearest its rest. Left out when its idle carries it about
/// ([`MOVES_CARRIED`]), and as [`make_model`] makes it when its idle bends nothing. One that plays
/// as AC2's creatures do is left out where it stands on AC2's ground ([`plays_as_creature`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_frozen(
    wr: &WorldRecords,
    ac2: &Ac2,
    object: u32,
    pictures: &mut Pictures,
    ids: &mut Ids,
    out: &mut Records,
    max_levels: usize,
) -> Result<Result<Model, &'static str>, String> {
    let parts = parts_of(
        wr,
        auberean_primitives::DataId(object),
        &Mat4::IDENTITY,
        auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
    );
    let meshes: Vec<Option<Mesh>> = parts.iter().map(|p| wr.get::<Mesh>(p.mesh.0)).collect();
    let Stance::Moving(frames, _, freeze) = stance(wr, &parts, &meshes) else {
        return make_model(wr, ac2, object, false, pictures, ids, out, max_levels);
    };
    if freeze.carried > FROZEN_CARRIED {
        return Ok(Err(MOVES_CARRIED));
    }
    let still = frames.into_iter().nth(freeze.nearest).unwrap_or_default();
    let tested_at = object_scale(wr, object);
    let passes = players_pass(wr, object, None);
    let rounds = Rounds::of(wr, object, &meshes, tested_at);
    let rounded = rounds != Rounds::default();
    let rounds = if passes { Rounds::default() } else { rounds };
    make_still(
        ac2,
        &parts,
        meshes,
        still,
        MADE_FROZEN,
        0.0,
        tested_at,
        passes,
        rounds,
        rounded,
        pictures,
        ids,
        out,
        max_levels,
    )
}

/// The scale AC2 tests object `object`'s collision at along each axis, sign and all: its entity
/// records' scales times its look's, as its parts are drawn at, with no part's own.
fn object_scale(wr: &WorldRecords, object: u32) -> auberean_primitives::Vec3 {
    use auberean_world::place::PlaceRecords as _;
    let mut s = auberean_primitives::Vec3::new(1.0, 1.0, 1.0);
    let times = |s: auberean_primitives::Vec3, k: auberean_primitives::Vec3| {
        auberean_primitives::Vec3::new(s.x * k.x, s.y * k.y, s.z * k.z)
    };
    let mut id = auberean_primitives::DataId(object);
    // An entity names another or a look; a look ends it.
    for _ in 0..8 {
        match id.0 >> 24 {
            0x47 => {
                let Some(e) = wr.entity(id) else {
                    break;
                };
                s = times(
                    s,
                    e.scale
                        .unwrap_or(auberean_primitives::Vec3::new(1.0, 1.0, 1.0)),
                );
                id = e.object.map_or(
                    auberean_primitives::DataId::NONE,
                    auberean_primitives::DataId,
                );
            }
            0x1F => {
                if let Ok(look) = auberean_world::look::Look::of_record(wr, id) {
                    s = times(s, look.scale);
                }
                break;
            }
            _ => break,
        }
    }
    s
}

/// A moving object as AC1 parts, one for each mesh carried whole by a bone and one for each bone
/// of a mesh whose every vertex is wholly on one bone, each placed by its own frame at every
/// frame of the idle; a part that does not move keeps its collision, one that moves has none, and
/// none does when AC2's player `passes` through it.
#[allow(clippy::too_many_arguments)]
fn make_mover(
    ac2: &Ac2,
    parts: &[Part],
    meshes: Vec<Option<Mesh>>,
    frames: &[Vec<Carry>],
    looped: bool,
    tested_at: auberean_primitives::Vec3,
    passes: bool,
    pictures: &mut Pictures,
    ids: &mut Ids,
    out: &mut Records,
    max_levels: usize,
) -> Result<Result<Model, &'static str>, String> {
    // Each piece: its part, the vertices it takes (none: all), and its transform at each frame.
    let mut pieces: Vec<(usize, Option<Vec<bool>>, Vec<Mat4>)> = Vec::new();
    for (i, m) in meshes.iter().enumerate() {
        let Some(m) = m else {
            continue;
        };
        match &frames[0][i] {
            Carry::Whole(_) => {
                let at = frames
                    .iter()
                    .map(|f| match &f[i] {
                        Carry::Whole(t) => *t,
                        Carry::Skinned(_, t) => *t,
                    })
                    .collect();
                pieces.push((i, None, at));
            }
            Carry::Skinned(..) => {
                let Some(inf) = influences(&m.vertices) else {
                    continue;
                };
                let mut on: Vec<u8> = Vec::with_capacity(inf.len());
                for v in &inf {
                    match wholly_on(v) {
                        Some(bone) => on.push(bone),
                        None => return Ok(Err(MOVES_BENDING)),
                    }
                }
                let mut bones = on.clone();
                bones.sort_unstable();
                bones.dedup();
                for bone in bones {
                    let at = frames
                        .iter()
                        .map(|f| match &f[i] {
                            Carry::Skinned(palette, t) => palette
                                .get(usize::from(bone))
                                .copied()
                                .unwrap_or(Mat4::IDENTITY)
                                .then(t),
                            Carry::Whole(t) => *t,
                        })
                        .collect();
                    pieces.push((i, Some(on.iter().map(|&b| b == bone).collect()), at));
                }
            }
        }
    }
    let mut model_parts = Vec::new();
    let mut anim: Vec<Vec<Frame>> = vec![Vec::new(); frames.len()];
    let mut verts = Vec::new();
    let mut corners = Vec::new();
    let (mut triangles, mut physics) = (0, 0);
    // The collision of the parts that do not move, where their meshes store it, and how far that
    // is from where they stand.
    let mut collision = Collision::default();
    let mut kept = 0.0f32;
    let mut shown = std::collections::BTreeSet::new();
    let mut details = BTreeMap::new();
    for (i, only, at) in pieces {
        let Some((scale, _, _)) = split_rigid(&at[0]) else {
            return Ok(Err(MOVES_SCALING));
        };
        let mut placed = Vec::with_capacity(at.len());
        for t in &at {
            let Some((s, q, o)) = split_rigid(t) else {
                return Ok(Err(MOVES_SCALING));
            };
            let off = (s.x - scale.x)
                .abs()
                .max((s.y - scale.y).abs())
                .max((s.z - scale.z).abs());
            if off > SAME * scale.x.max(scale.y).max(scale.z) {
                return Ok(Err(MOVES_SCALING));
            }
            placed.push(Frame::new(
                Vec3::new(o.x, o.y, o.z),
                Quat {
                    w: q.w,
                    x: q.x,
                    y: q.y,
                    z: q.z,
                },
            ));
        }
        let still = at
            .iter()
            .all(|t| Carry::Whole(*t).differs(&Carry::Whole(at[0])) <= SAME);
        let Some(m) = meshes[i].clone() else {
            continue;
        };
        let input = Input {
            m,
            carry: Carry::Whole(Mat4::from_parts(
                auberean_primitives::Vec3::new(0.0, 0.0, 0.0),
                auberean_primitives::Quat::IDENTITY,
                scale,
            )),
            only,
            detail: parts[i].detail,
            look: parts[i].look.clone(),
            physics: still,
            scale: tested_at,
        };
        let Some(b) = build(ac2, vec![input], pictures, ids, out, max_levels)? else {
            continue;
        };
        let first = Mat4::from_parts(
            auberean_primitives::Vec3::new(
                placed[0].origin.x,
                placed[0].origin.y,
                placed[0].origin.z,
            ),
            auberean_primitives::Quat {
                w: placed[0].rotation.w,
                x: placed[0].rotation.x,
                y: placed[0].rotation.y,
                z: placed[0].rotation.z,
            },
            auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
        );
        let (plo, phi) = box_of(&b.corners, &b.collision.points);
        for f in &placed {
            let t = Mat4::from_parts(
                auberean_primitives::Vec3::new(f.origin.x, f.origin.y, f.origin.z),
                auberean_primitives::Quat {
                    w: f.rotation.w,
                    x: f.rotation.x,
                    y: f.rotation.y,
                    z: f.rotation.z,
                },
                auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
            );
            for k in 0..8u32 {
                let c = auberean_primitives::Vec3::new(
                    if k & 1 == 0 { plo.x } else { phi.x },
                    if k & 2 == 0 { plo.y } else { phi.y },
                    if k & 4 == 0 { plo.z } else { phi.z },
                );
                let p = t.point(c);
                corners.push(Vec3::new(p.x, p.y, p.z));
            }
        }
        verts.extend(b.corners.iter().map(|c| {
            let p = first.point(auberean_primitives::Vec3::new(c.x, c.y, c.z));
            Vec3::new(p.x, p.y, p.z)
        }));
        for id in &b.parts {
            model_parts.push(*id);
            for (k, f) in placed.iter().enumerate() {
                anim[k].push(*f);
            }
        }
        // Its collision where the mesh stores it, as AC2 tests it, not where the part stands.
        for c in &b.collision.points {
            let p = first.point(auberean_primitives::Vec3::new(c.x, c.y, c.z));
            kept = kept.max(between(Vec3::new(p.x, p.y, p.z), *c));
        }
        collision.add(&b.collision);
        triangles += b.triangles;
        physics += b.physics;
        shown.extend(b.shown);
        details.extend(b.details);
    }
    if model_parts.is_empty() {
        return Ok(Err(DRAWS_NOTHING));
    }
    let (lo, hi) = bounds(corners.iter().copied());
    verts.extend(collision.points.iter().copied());
    let passed = passes && !collision.rings.is_empty();
    let collision = (!passes && !collision.rings.is_empty()).then_some(collision);
    let collision_part = collision
        .as_ref()
        .map(|c| collision_model(c, Vec3::new(1.0, 1.0, 1.0), ids, out))
        .transpose()?;
    Ok(Ok(Model {
        parts: model_parts,
        lo,
        hi,
        xy: reach(&corners),
        verts,
        collision,
        collision_part,
        triangles,
        physics,
        kept,
        shown,
        details,
        made: MADE_MOVING,
        off: 0.0,
        frames: Some(anim),
        looped,
        rounds: Rounds::default(),
        passed,
    }))
}

/// The bone a vertex is wholly on, its influences on that bone together (one bone may be named
/// more than once), when it is.
fn wholly_on(v: &Influences) -> Option<u8> {
    let n = usize::from(v.count).min(v.bones.len());
    let total: f32 = v.weights[..n].iter().sum();
    let on = |bone: u8| -> f32 {
        (0..n)
            .filter(|&k| v.bones[k] == bone)
            .map(|k| v.weights[k])
            .sum()
    };
    let best = (0..n)
        .map(|k| v.bones[k])
        .max_by(|&a, &b| on(a).total_cmp(&on(b)))?;
    (total > 0.0 && on(best) >= WHOLLY * total).then_some(best)
}

/// The box holding every point.
fn bounds(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.fold(
        (
            Vec3::new(f32::MAX, f32::MAX, f32::MAX),
            Vec3::new(f32::MIN, f32::MIN, f32::MIN),
        ),
        |(lo, hi), p| {
            (
                Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        },
    )
}

/// The box of what is `drawn`, or of what is `collided` with where nothing is drawn.
fn box_of(drawn: &[Vec3], collided: &[Vec3]) -> (Vec3, Vec3) {
    let held = if drawn.is_empty() { collided } else { drawn };
    bounds(held.iter().copied())
}

/// How far apart two points stand, meters.
fn between(a: Vec3, b: Vec3) -> f32 {
    let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
    (x * x + y * y + z * z).sqrt()
}

/// The farthest any point stands from the upright through the origin.
fn reach(points: &[Vec3]) -> f32 {
    points
        .iter()
        .map(|p| (p.x * p.x + p.y * p.y).sqrt())
        .fold(0.0, f32::max)
}

/// One mesh to lay into a model: where its vertices stand, the vertices whose polygons it takes
/// (none: all), what its part's look does to it, and whether its collision is kept.
struct Input {
    m: Mesh,
    carry: Carry,
    only: Option<Vec<bool>>,
    detail: Option<[auberean_assets::setup::DetailDistances; 3]>,
    look: Option<std::sync::Arc<PartLook>>,
    physics: bool,
    /// The object's scale along each axis, sign and all, which its collision is tested at.
    scale: auberean_primitives::Vec3,
}

/// What laying meshes into AC1 models made.
struct Built {
    parts: Vec<DataId>,
    /// Every vertex of the most detailed level, where the meshes stand.
    corners: Vec<Vec3>,
    /// The meshes' collision, where they store it (none when they have none).
    collision: Collision,
    /// How far that collision stands from where the meshes are drawn, at most, meters.
    kept: f32,
    triangles: usize,
    physics: usize,
    shown: std::collections::BTreeSet<(u32, u32, &'static str)>,
    /// Each surface made whose material AC2 details, with the detail ([`Model::details`]).
    details: BTreeMap<DataId, (u32, [f32; 2])>,
}

/// The level a mesh draws at its most detailed: the one of the most triangles (the first of
/// those), when it has any level.
fn most_detailed(m: &Mesh) -> Option<usize> {
    let total = |l: &auberean_assets::mesh::DetailLevel| {
        l.fragments.iter().map(|f| f.indices.len()).sum::<usize>()
    };
    (0..m.levels.len()).max_by_key(|&k| (total(&m.levels[k]), usize::MAX - k))
}

/// Mesh `m` as meshes that each keep at most `most` vertices, and for each the number in `m` of
/// each of its vertices. Its most detailed level's triangles, then its physics polygons, are taken
/// in the mesh's order, each into the mesh being filled while its corners fit there and into a
/// new one when they do not; a mesh keeps the vertices its share names, in the order it first
/// names them. A mesh within the limit is itself. A cut mesh draws at that one level and has no
/// trees: the models it becomes are given theirs.
fn cut_to_fit(m: &Mesh, most: usize) -> Vec<(Mesh, Vec<usize>)> {
    let count = m.vertices.count as usize;
    if count <= most {
        return vec![(m.clone(), (0..count).collect())];
    }
    let stride = auberean_assets::mesh::vertex_size(m.vertices.format);
    let best = most_detailed(m);
    // Each share: the triangles of each fragment, the physics polygons, the vertices named.
    struct Share {
        triangles: Vec<Vec<u16>>,
        physics: Vec<auberean_assets::mesh::MeshPolygon>,
        number: BTreeMap<u16, u16>,
        order: Vec<usize>,
    }
    let fragments = best.map_or(0, |b| m.levels[b].fragments.len());
    let new_share = || Share {
        triangles: vec![Vec::new(); fragments],
        physics: Vec::new(),
        number: BTreeMap::new(),
        order: Vec::new(),
    };
    let mut shares = vec![new_share()];
    let take = |corners: &[u16], shares: &mut Vec<Share>| -> Vec<u16> {
        let fresh = |s: &Share| {
            let mut seen: Vec<u16> = corners
                .iter()
                .copied()
                .filter(|c| !s.number.contains_key(c))
                .collect();
            seen.sort_unstable();
            seen.dedup();
            seen.len()
        };
        let last = shares.len() - 1;
        if !shares[last].order.is_empty() && shares[last].order.len() + fresh(&shares[last]) > most
        {
            shares.push(new_share());
        }
        let s = shares.last_mut().expect("a share");
        corners
            .iter()
            .map(|&c| {
                let next = u16::try_from(s.order.len()).unwrap_or(u16::MAX);
                *s.number.entry(c).or_insert_with(|| {
                    s.order.push(usize::from(c));
                    next
                })
            })
            .collect()
    };
    if let Some(b) = best {
        for (fi, f) in m.levels[b].fragments.iter().enumerate() {
            for tri in f.indices.as_chunks::<3>().0 {
                if tri.iter().any(|&i| usize::from(i) >= count) {
                    continue;
                }
                let at = take(tri, &mut shares);
                shares.last_mut().expect("a share").triangles[fi].extend(at);
            }
        }
    }
    for p in &m.physics_polygons {
        if p.vertices.iter().any(|&i| usize::from(i) >= count) {
            continue;
        }
        let at = take(&p.vertices, &mut shares);
        shares
            .last_mut()
            .expect("a share")
            .physics
            .push(auberean_assets::mesh::MeshPolygon {
                id: p.id,
                vertices: at,
            });
    }
    shares
        .into_iter()
        .filter(|s| !s.order.is_empty())
        .map(|s| {
            let mut bytes = Vec::with_capacity(s.order.len() * stride);
            for &k in &s.order {
                bytes.extend_from_slice(&m.vertices.bytes[k * stride..(k + 1) * stride]);
            }
            let levels = best.map_or_else(Vec::new, |b| {
                let l = &m.levels[b];
                vec![auberean_assets::mesh::DetailLevel {
                    degrade: l.degrade,
                    detail: l.detail,
                    fragments: l
                        .fragments
                        .iter()
                        .zip(s.triangles)
                        .filter(|(_, t)| !t.is_empty())
                        .map(|(f, t)| auberean_assets::mesh::Fragment {
                            material: f.material,
                            indices: std::sync::Arc::new(t),
                        })
                        .collect(),
                }]
            });
            let cut = Mesh {
                vertices: auberean_assets::mesh::VertexArray {
                    format: m.vertices.format,
                    count: u32::try_from(s.order.len()).unwrap_or(u32::MAX),
                    bytes,
                    bounds: m.vertices.bounds,
                },
                levels,
                polygons: Vec::new(),
                polygon_tree: None,
                physics_polygons: s.physics,
                physics_tree: None,
                ..m.clone()
            };
            (cut, s.order)
        })
        .collect()
}

/// `input` as inputs whose meshes each keep at most [`MAX_VERTICES`] vertices ([`cut_to_fit`]),
/// each taking the vertices of its own that `input` takes.
fn cut_input(input: Input) -> Vec<Input> {
    if input.m.vertices.count as usize <= MAX_VERTICES {
        return vec![input];
    }
    cut_to_fit(&input.m, MAX_VERTICES)
        .into_iter()
        .map(|(m, order)| Input {
            m,
            carry: input.carry.clone(),
            only: input.only.as_ref().map(|o| {
                order
                    .iter()
                    .map(|&k| o.get(k).copied().unwrap_or(false))
                    .collect()
            }),
            detail: input.detail,
            look: input.look.clone(),
            physics: input.physics,
            scale: input.scale,
        })
        .collect()
}

/// Meshes laid into AC1 models (more where one would pass AC1's vertex limit, a mesh that would
/// itself pass it cut first, [`cut_to_fit`]), each with its levels of detail; `None` when they draw
/// nothing (and collide with nothing they are drawn clear for).
#[allow(clippy::too_many_lines)]
fn build(
    ac2: &Ac2,
    inputs: Vec<Input>,
    pictures: &mut Pictures,
    ids: &mut Ids,
    out: &mut Records,
    max_levels: usize,
) -> Result<Option<Built>, String> {
    let inputs: Vec<Input> = inputs.into_iter().flat_map(cut_input).collect();
    // Each mesh: its vertices in the object's frame, the levels it is drawn at (its most
    // detailed, then the coarser ones AC2 marks for its highest model detail, each with the
    // distance AC2 hands over to it at), and the piece it goes in.
    struct Drawn {
        m: Mesh,
        vs: Vec<SwVertex>,
        levels: Vec<usize>,
        from: Vec<f64>,
        piece: usize,
        /// What its part's look does to its materials.
        look: Option<std::sync::Arc<PartLook>>,
        only: Option<Vec<bool>>,
        physics: bool,
        /// Its vertices where the mesh stores them, at the object's scale: where its collision
        /// is tested.
        stored: Vec<Vec3>,
        /// Whether that scale turns it inside out.
        inside_out: bool,
    }
    let mut drawn: Vec<Drawn> = Vec::new();
    // Whether any of the meshes has a level that draws: one with none is AC2's collision alone.
    let mut any_drawn = false;
    let mut sizes: Vec<usize> = vec![0];
    for Input {
        m,
        carry,
        only,
        detail,
        look,
        physics: keeps_physics,
        scale: tested_at,
    } in inputs
    {
        let Some(vs) = m.vertices.attributes() else {
            continue;
        };
        let inf = influences(&m.vertices);
        let total = |l: &auberean_assets::mesh::DetailLevel| {
            l.fragments.iter().map(|f| f.indices.len()).sum::<usize>()
        };
        let best = (0..m.levels.len()).max_by_key(|&k| (total(&m.levels[k]), usize::MAX - k));
        let has_drawn = best.is_some_and(|k| total(&m.levels[k]) > 0);
        any_drawn |= has_drawn;
        if (!has_drawn && m.physics_polygons.is_empty()) || vs.len() > MAX_VERTICES {
            continue;
        }
        let bit = 1u32 << 2;
        let mut marked: Vec<usize> = (0..m.levels.len())
            .filter(|&k| m.levels[k].detail & bit != 0)
            .collect();
        if marked.is_empty() {
            marked = (0..m.levels.len()).collect();
        }
        let at_best = best
            .and_then(|b| marked.iter().position(|&k| k == b))
            .unwrap_or(0);
        let distances = detail.map_or_else(Vec::new, |d| {
            crate::ac2_look::source::level_distances(&d[2], marked.len())
        });
        let mut levels: Vec<usize> = best.into_iter().collect();
        let mut from = Vec::new();
        for (i, &k) in marked.iter().enumerate().skip(at_best + 1) {
            if let Some(&d) = distances.get(i - 1) {
                if total(&m.levels[k]) > 0 && d.is_finite() && d > 0.0 {
                    levels.push(k);
                    from.push(d);
                }
            }
        }
        if *sizes.last().unwrap_or(&0) + vs.len() > MAX_VERTICES && *sizes.last().unwrap_or(&0) > 0
        {
            sizes.push(0);
        }
        let piece = sizes.len() - 1;
        *sizes.last_mut().expect("a piece") += vs.len();
        let up = auberean_primitives::Vec3::new(0.0, 0.0, 1.0);
        let stored = vs
            .iter()
            .map(|v| {
                Vec3::new(
                    v.position.x * tested_at.x,
                    v.position.y * tested_at.y,
                    v.position.z * tested_at.z,
                )
            })
            .collect();
        // Turned inside out by an odd number of axes scaled negative, its polygons face back out.
        let inside_out = tested_at.x * tested_at.y * tested_at.z < 0.0;
        let vs = vs
            .iter()
            .enumerate()
            .map(|(k, v)| {
                let (p, n) = carry.vertex(
                    inf.as_ref().and_then(|i| i.get(k)),
                    v.position,
                    v.normal.unwrap_or(up),
                );
                let n = auberean_world::math::normalize(n);
                let n = if n.x.is_finite() && (n.x != 0.0 || n.y != 0.0 || n.z != 0.0) {
                    n
                } else {
                    up
                };
                let uv = v.uv.unwrap_or([0.0, 0.0]);
                SwVertex {
                    id: i16::try_from(k).unwrap_or(0),
                    position: Vec3::new(p.x, p.y, p.z),
                    normal: Vec3::new(n.x, n.y, n.z),
                    uvs: vec![(uv[0], uv[1])],
                }
            })
            .collect();
        drawn.push(Drawn {
            m,
            vs,
            levels,
            from,
            piece,
            look,
            only,
            physics: keeps_physics,
            stored,
            inside_out,
        });
    }
    // The model's levels: at each, every mesh at the coarsest of its levels handed over to by then.
    let steps = hand_overs(
        drawn.iter().flat_map(|d| d.from.iter().copied()),
        max_levels,
    );
    let mut surfaces = BTreeMap::new();
    let mut shown = std::collections::BTreeSet::new();
    // Each surface made, and the detail AC2 draws its material with, if any.
    let mut details: BTreeMap<DataId, Option<(u32, [f32; 2])>> = BTreeMap::new();
    let (mut triangles, mut physics) = (0, 0);
    // The meshes' collision, where they store it, and how far that is from where they are drawn.
    let mut collision = Collision::default();
    let mut kept = 0.0f32;
    // Per piece, per level: its geometry.
    let mut levels: Vec<Vec<Piece>> = Vec::new();
    for level in 0..=steps.len() {
        let mut pieces: Vec<Piece> = (0..sizes.len()).map(|_| Piece::default()).collect();
        for d in &drawn {
            let piece = &mut pieces[d.piece];
            let base = piece.vertices.len();
            piece.vertices.extend(d.vs.iter().enumerate().map(|(k, v)| {
                let mut v = v.clone();
                v.id = i16::try_from(base + k).unwrap_or(0);
                v
            }));
            let id_of = |i: u16| u16::try_from(base + usize::from(i)).ok();
            // A polygon is taken when every vertex it names is one taken.
            let taken = |ring: &[u16]| {
                d.only.as_ref().is_none_or(|o| {
                    ring.iter()
                        .all(|&i| o.get(usize::from(i)).copied().unwrap_or(false))
                })
            };
            let at = if level == 0 {
                0
            } else {
                d.from
                    .iter()
                    .filter(|&&f| f <= steps[level - 1] * 1.02)
                    .count()
            };
            if let Some(&k) = d.levels.get(at) {
                for f in &d.m.levels[k].fragments {
                    let Some(&mi) = d.m.materials.get(f.material as usize) else {
                        continue;
                    };
                    if !f.indices.as_chunks::<3>().0.iter().any(|t| taken(t)) {
                        continue;
                    }
                    let (made, list, way) = surface_of(
                        ac2,
                        mi.0,
                        d.m.kind,
                        d.look.as_deref(),
                        pictures,
                        ids,
                        out,
                        &mut surfaces,
                    )?;
                    if level == 0 {
                        shown.insert((mi.0, list, way));
                    }
                    // A material AC2 draws clear draws nothing here either.
                    let Some((surface, both)) = made else {
                        continue;
                    };
                    details.entry(surface).or_insert_with(|| {
                        dereth_ac2_convert::surface::detail_of(
                            ac2,
                            mi.0,
                            d.m.kind,
                            d.look.as_deref(),
                        )
                    });
                    let s = piece.surface(surface);
                    for tri in f.indices.as_chunks::<3>().0 {
                        if !taken(tri) {
                            continue;
                        }
                        let Some(v) = tri.iter().map(|&i| id_of(i)).collect::<Option<Vec<u16>>>()
                        else {
                            continue;
                        };
                        if usize::from(*v.iter().max().unwrap_or(&0)) >= piece.vertices.len() {
                            continue;
                        }
                        piece.polygons.push(Polygon {
                            poly_id: i16::try_from(piece.polygons.len()).unwrap_or(i16::MAX),
                            num_pts: 3,
                            stippling: 1,
                            sides_type: i32::from(both),
                            pos_surface: s,
                            neg_surface: s,
                            vertex_ids: v,
                            pos_uv_indices: Some(vec![0; 3]),
                            neg_uv_indices: both.then(|| vec![0; 3]),
                        });
                        triangles += usize::from(level == 0);
                    }
                }
            }
            // Collision is the most detailed level's alone, at the mesh's own vertices.
            if level > 0 || !d.physics {
                continue;
            }
            let mut held = Piece {
                vertices: d
                    .stored
                    .iter()
                    .map(|&position| SwVertex {
                        id: 0,
                        position,
                        normal: Vec3::ZERO,
                        uvs: Vec::new(),
                    })
                    .collect(),
                ..Piece::default()
            };
            for p in &d.m.physics_polygons {
                if !taken(&p.vertices)
                    || p.vertices.len() < 3
                    || p.vertices.iter().any(|&i| usize::from(i) >= d.stored.len())
                {
                    continue;
                }
                for &i in &p.vertices {
                    let (a, b) = (d.vs[usize::from(i)].position, d.stored[usize::from(i)]);
                    kept = kept.max(between(a, b));
                }
                held.physics.push(Polygon {
                    poly_id: 0,
                    num_pts: u8::try_from(p.vertices.len()).unwrap_or(u8::MAX),
                    stippling: 4,
                    sides_type: 0,
                    pos_surface: 0,
                    neg_surface: 0,
                    vertex_ids: if d.inside_out {
                        p.vertices.iter().rev().copied().collect()
                    } else {
                        p.vertices.clone()
                    },
                    pos_uv_indices: None,
                    neg_uv_indices: None,
                });
                physics += 1;
            }
            collision.take(&mut held);
        }
        levels.push(pieces);
    }
    let keep: Vec<usize> = (0..sizes.len())
        .filter(|&p| !levels[0][p].polygons.is_empty())
        .collect();
    // A model that draws nothing is left out, unless it collides and AC2 draws it clear or its
    // meshes are AC2's collision alone, drawn at no level: its collision stays, unseen, as AC2's
    // does.
    let clear = shown.iter().any(|s| s.2 == Shown::CLEAR);
    if keep.iter().all(|&p| levels[0][p].polygons.is_empty())
        && !((clear || !any_drawn) && physics > 0)
    {
        return Ok(None);
    }
    // Each piece as an AC1 model, its coarser levels as the models its detail-level record names.
    let mut part_ids = Vec::with_capacity(keep.len());
    let mut corners: Vec<Vec3> = Vec::new();
    for &p in &keep {
        let degrade = (!steps.is_empty()).then(|| ids.next(0x11));
        let mut level_ids = Vec::with_capacity(levels.len());
        for (level, pieces) in levels.iter_mut().enumerate() {
            let mut piece = std::mem::take(&mut pieces[p]);
            join_piece(&mut piece);
            let va = VertexArray {
                vertex_type: 1,
                vertices: piece.vertices,
            };
            if level == 0 {
                corners.extend(va.vertices.iter().map(|v| v.position));
            }
            let drawing = dereth_builder::bsp::drawing(&va, &piece.polygons);
            let sort_center = drawing
                .nodes
                .first()
                .and_then(|n| n.sphere)
                .map_or(Vec3::ZERO, |s| s.center);
            let id = ids.next(0x01);
            let named = if level == 0 { degrade } else { None };
            let g = GfxObj {
                id,
                flags: 2 | if named.is_some() { 8 } else { 0 },
                surfaces: piece.surfaces,
                vertex_array: va,
                physics_polygons: Vec::new(),
                physics_bsp: None,
                sort_center,
                polygons: piece.polygons,
                drawing_bsp: Some(drawing),
                did_degrade: named,
            };
            out.add(
                id,
                g.encode_for(EraId::Eor)
                    .map_err(|e| format!("{id:?}: {e}"))?,
            );
            level_ids.push(id);
        }
        if let Some(degrade) = degrade {
            // Each level drawn out to where the next takes over; the last out to any distance.
            #[allow(clippy::cast_possible_truncation)]
            let degrades = level_ids
                .iter()
                .enumerate()
                .map(|(k, &gfxobj_id)| {
                    let d = steps.get(k).map_or(f32::MAX, |&d| d as f32);
                    dereth_assets::motion::GfxObjInfo {
                        gfxobj_id,
                        degrade_mode: 1,
                        min_dist: d,
                        ideal_dist: d,
                        max_dist: d,
                    }
                })
                .collect();
            let info = dereth_assets::motion::GfxObjDegradeInfo {
                id: degrade,
                degrades,
            };
            out.add(
                degrade,
                info.encode_for(EraId::Eor)
                    .map_err(|e| format!("{degrade:?}: {e}"))?,
            );
        }
        part_ids.push(level_ids[0]);
    }
    Ok(Some(Built {
        parts: part_ids,
        corners,
        collision,
        kept,
        triangles,
        physics,
        shown,
        details: details
            .into_iter()
            .filter_map(|(s, d)| Some((s, d?)))
            .collect(),
    }))
}

/// A static's collision: the corners its physics polygons name, in the entity's frame at scale 1,
/// and each polygon's ring of them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Collision {
    pub(crate) points: Vec<Vec3>,
    pub(crate) rings: Vec<Vec<u16>>,
}

impl Collision {
    /// Take `piece`'s physics polygons, with the corners they name.
    fn take(&mut self, piece: &mut Piece) {
        let mut at: BTreeMap<u16, u16> = BTreeMap::new();
        for poly in std::mem::take(&mut piece.physics) {
            let mut ring = Vec::with_capacity(poly.vertex_ids.len());
            for &i in &poly.vertex_ids {
                let Some(v) = piece.vertices.get(usize::from(i)) else {
                    continue;
                };
                let k = *at.entry(i).or_insert_with(|| {
                    self.points.push(v.position);
                    u16::try_from(self.points.len() - 1).unwrap_or(u16::MAX)
                });
                ring.push(k);
            }
            if ring.len() >= 3 {
                self.rings.push(ring);
            }
        }
    }

    /// Add `other`'s polygons.
    fn add(&mut self, other: &Self) {
        let base = self.points.len();
        self.points.extend(other.points.iter().copied());
        self.rings.extend(other.rings.iter().map(|r| {
            r.iter()
                .map(|&i| u16::try_from(base + usize::from(i)).unwrap_or(u16::MAX))
                .collect()
        }));
    }
}

/// Whether polygons `rings` (corners welded to one number a place) close round an inside: every
/// edge met by exactly two of them, running opposite ways. An edge from a corner to itself, left by
/// a polygon that welded flat, closes nothing and opens nothing.
fn closes<K>(rings: &[(K, Vec<u16>)]) -> bool {
    let mut edges: BTreeMap<(u16, u16), i32> = BTreeMap::new();
    for (_, ring) in rings {
        for (k, &a) in ring.iter().enumerate() {
            let b = ring[(k + 1) % ring.len()];
            if a != b {
                *edges.entry((a, b)).or_default() += 1;
            }
        }
    }
    !edges.is_empty()
        && edges
            .iter()
            .all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1))
}

/// A model of `c` alone at scale `k`: physics polygons and their tree, nothing drawn.
fn collision_model(
    c: &Collision,
    k: Vec3,
    ids: &mut Ids,
    out: &mut Records,
) -> Result<DataId, String> {
    let pos: Vec<[f64; 3]> = c
        .points
        .iter()
        .map(|p| {
            [
                f64::from(p.x * k.x),
                f64::from(p.y * k.y),
                f64::from(p.z * k.z),
            ]
        })
        .collect();
    let mut first: BTreeMap<[u32; 3], u16> = BTreeMap::new();
    let weld: Vec<u16> = pos
        .iter()
        .enumerate()
        .map(|(i, p)| {
            #[allow(clippy::cast_possible_truncation)]
            let key = p.map(|v| (v as f32).to_bits());
            *first
                .entry(key)
                .or_insert(u16::try_from(i).unwrap_or(u16::MAX))
        })
        .collect();
    let rings: Vec<(u8, Vec<u16>)> = c
        .rings
        .iter()
        .map(|r| (0, r.iter().map(|&i| weld[usize::from(i)]).collect()))
        .collect();
    let joined = crate::ac2_world::polys::join_flat(&rings, &pos);
    let solid = closes(&joined);
    // Only the corners a polygon names, numbered afresh.
    let mut new_id: BTreeMap<u16, u16> = BTreeMap::new();
    let mut vertices: Vec<SwVertex> = Vec::new();
    let mut polygons = Vec::with_capacity(joined.len());
    for (n, (_, ring)) in joined.into_iter().enumerate() {
        let mut ids_of = Vec::with_capacity(ring.len());
        for &i in &ring {
            let id = *new_id.entry(i).or_insert_with(|| {
                let p = pos[usize::from(i)];
                let at = vertices.len();
                #[allow(clippy::cast_possible_truncation)]
                vertices.push(SwVertex {
                    id: i16::try_from(at).unwrap_or(i16::MAX),
                    position: Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    uvs: Vec::new(),
                });
                u16::try_from(at).unwrap_or(u16::MAX)
            });
            ids_of.push(id);
        }
        polygons.push(Polygon {
            poly_id: i16::try_from(n).unwrap_or(i16::MAX),
            num_pts: u8::try_from(ids_of.len()).unwrap_or(u8::MAX),
            // No texture coordinates on a physics polygon.
            stippling: 4,
            sides_type: 0,
            pos_surface: 0,
            neg_surface: 0,
            vertex_ids: ids_of,
            pos_uv_indices: None,
            neg_uv_indices: None,
        });
    }
    let va = VertexArray {
        vertex_type: 1,
        vertices,
    };
    // A tree's solid leaves stand for the inside of what its polygons enclose. Many of AC2's rocks
    // and arches are open shells, with no back or no underside, and a solid leaf behind such a
    // shell reaches out through the opening: the open ground under an overhang would count as
    // inside the rock, and a body stepping down there would be refused its footing every few
    // frames. A shell that does not close has no inside, so its leaves are left open, as an indoor
    // cell's always are; it is still met wherever a polygon touches.
    let physics_bsp = dereth_builder::bsp::physics(&va, &polygons, solid);
    let id = ids.next(0x01);
    let g = GfxObj {
        id,
        flags: 1,
        surfaces: Vec::new(),
        vertex_array: va,
        physics_polygons: polygons,
        physics_bsp: Some(physics_bsp),
        sort_center: Vec3::ZERO,
        polygons: Vec::new(),
        drawing_bsp: None,
        did_degrade: None,
    };
    out.add(
        id,
        g.encode_for(EraId::Eor)
            .map_err(|e| format!("{id:?}: {e}"))?,
    );
    Ok(id)
}

/// Write `setup`.
///
/// # Errors
/// A height, radius or sphere of it that is not finite, or a record that will not encode.
pub(crate) fn add_setup(setup: &Setup, out: &mut Records) -> Result<(), String> {
    let id = setup.id;
    let (sorting, selection) = (setup.sorting_sphere, setup.selection_sphere);
    let finite = [sorting, selection].iter().all(|s| {
        let c = s.center;
        [c.x, c.y, c.z, s.radius].iter().all(|v| v.is_finite())
    }) && setup.height.is_finite()
        && setup.radius.is_finite();
    if !finite {
        return Err(format!(
            "{id:?}: a bound that is not finite (height {}, radius {}, {sorting:?}, {selection:?})",
            setup.height, setup.radius
        ));
    }
    out.add(
        id,
        setup
            .encode_for(EraId::Eor)
            .map_err(|e| format!("{id:?}: {e}"))?,
    );
    Ok(())
}

/// A setup that only collides: `c`'s polygons (corners about its origin, unturned), drawing
/// nothing ([`crate::ac2_world::ledges`]' ramps).
pub(crate) fn collision_setup(
    c: &Collision,
    ids: &mut Ids,
    out: &mut Records,
) -> Result<DataId, String> {
    let part = collision_model(c, Vec3::new(1.0, 1.0, 1.0), ids, out)?;
    let (lo, hi) = bounds(c.points.iter().copied());
    let center = lo.add(hi).mul(0.5);
    let sphere = Sphere {
        center,
        radius: hi.sub(lo).dot(hi.sub(lo)).sqrt() * 0.5,
    };
    let setup_id = ids.next(0x02);
    let setup = Setup {
        id: setup_id,
        flags: 4 | 8,
        parent_index: None,
        default_scale: None,
        allow_free_heading: true,
        has_physics_bsp: true,
        holding_locations: BTreeMap::new(),
        connection_points: BTreeMap::new(),
        placement_frames: BTreeMap::from([(
            0,
            Placement {
                frames: vec![Frame::new(Vec3::ZERO, Quat::IDENTITY)],
                hooks: Vec::new(),
            },
        )]),
        parts: vec![part],
        cylspheres: Vec::new(),
        spheres: Vec::new(),
        height: hi.z.max(0.0),
        radius: reach(&c.points),
        step_up_height: 0.0,
        step_down_height: 0.0,
        sorting_sphere: sphere,
        selection_sphere: sphere,
        lights: BTreeMap::new(),
        default_anim_id: DataId(0),
        default_script_id: DataId(0),
        default_mtable_id: DataId(0),
        default_stable_id: DataId(0),
        default_phstable_id: DataId(0),
        written_order: SetupOrder::default(),
    };
    add_setup(&setup, out)?;
    Ok(setup_id)
}

/// A static's AC1 setup at `scale`: its models, each scaled by the setup when the scale is not 1,
/// and raised `lift` meters (at the setup's own size) above its origin. A moving static's scale is
/// the same along each axis; its parts' frames at each frame of its idle are its animation, their
/// places scaled with it, and the first its resting placement.
pub(crate) fn setup_for(
    m: &Model,
    scale: [i32; 3],
    lift: f32,
    ids: &mut Ids,
    out: &mut Records,
) -> Result<DataId, String> {
    setup_playing(m, scale, lift, None, ids, out)
}

/// [`setup_for`], its object playing `played` as well: its default script starting the effects'
/// emitters beside its drawn parts, and the effects' lights its own.
pub(crate) fn setup_playing(
    m: &Model,
    scale: [i32; 3],
    lift: f32,
    played: Option<&effects::Played>,
    ids: &mut Ids,
    out: &mut Records,
) -> Result<DataId, String> {
    #[allow(clippy::cast_precision_loss)]
    let k = Vec3::new(
        scale[0] as f32 / 1000.0,
        scale[1] as f32 / 1000.0,
        scale[2] as f32 / 1000.0,
    );
    let unit = scale == [1000, 1000, 1000];
    let (lo, hi) = (
        Vec3::new(m.lo.x * k.x, m.lo.y * k.y, m.lo.z * k.z + lift),
        Vec3::new(m.hi.x * k.x, m.hi.y * k.y, m.hi.z * k.z + lift),
    );
    let center = lo.add(hi).mul(0.5);
    let sphere = Sphere {
        center,
        radius: hi.sub(lo).dot(hi.sub(lo)).sqrt() * 0.5,
    };
    // Its collision is a part of its own, made at the static's size: AC1 files a static into the
    // cells its parts' boxes reach as they are at a scale of 1, and scales its collision by the
    // scale's height alone, so a collision scaled by the setup would be met only near its middle,
    // and wrongly where the scale differs between axes.
    let collision = match (&m.collision, unit) {
        (None, _) => None,
        (Some(_), true) => m.collision_part,
        (Some(c), false) => Some(collision_model(c, k, ids, out)?),
    };
    let mut parts = m.parts.clone();
    parts.extend(collision);
    // A moving static's frames, the collision part standing where it was made at each.
    let frames: Option<Vec<Vec<Frame>>> = m.frames.as_ref().map(|frames| {
        frames
            .iter()
            .map(|f| {
                f.iter()
                    .map(|p| {
                        Frame::new(
                            Vec3::new(p.origin.x * k.x, p.origin.y * k.y, p.origin.z * k.z + lift),
                            p.rotation,
                        )
                    })
                    .chain(collision.map(|_| Frame::new(Vec3::new(0.0, 0.0, lift), Quat::IDENTITY)))
                    .collect()
            })
            .collect()
    });
    let anim_id = match &frames {
        Some(frames) => {
            let id = ids.next(0x03);
            let anim = dereth_assets::Animation {
                id,
                flags: 0,
                num_parts: u32::try_from(parts.len()).unwrap_or(0),
                num_frames: u32::try_from(frames.len()).unwrap_or(0),
                has_hooks: false,
                pos_frames: None,
                part_frames: frames
                    .iter()
                    .map(|f| dereth_assets::geometry::AnimFrame {
                        frames: f.clone(),
                        hooks: Vec::new(),
                    })
                    .collect(),
            };
            out.add(
                id,
                anim.encode_for(EraId::Eor)
                    .map_err(|e| format!("{id:?}: {e}"))?,
            );
            id
        }
        None => DataId(0),
    };
    let resting = frames
        .as_ref()
        .and_then(|f| f.first().cloned())
        .unwrap_or_else(|| {
            vec![Frame::new(Vec3::new(0.0, 0.0, lift), Quat::IDENTITY); parts.len()]
        });
    // With no polygons to collide with, its cylinders or spheres, scaled by the scale's height as
    // AC2 scales them.
    let (cylspheres, spheres) = if collision.is_none() {
        m.rounds.placed(k.z.abs(), lift)
    } else {
        (Vec::new(), Vec::new())
    };
    let setup_id = ids.next(0x02);
    let setup = Setup {
        id: setup_id,
        flags: 4 | if unit { 0 } else { 2 } | if collision.is_some() { 8 } else { 0 },
        parent_index: None,
        default_scale: (!unit).then(|| {
            let mut s = vec![k; m.parts.len()];
            s.extend(collision.map(|_| Vec3::new(1.0, 1.0, 1.0)));
            s
        }),
        allow_free_heading: true,
        has_physics_bsp: collision.is_some(),
        holding_locations: BTreeMap::new(),
        connection_points: BTreeMap::new(),
        placement_frames: BTreeMap::from([(
            0,
            Placement {
                frames: resting,
                hooks: Vec::new(),
            },
        )]),
        parts,
        cylspheres,
        spheres,
        height: hi.z.max(0.0),
        radius: m.xy * k.x.abs().max(k.y.abs()),
        step_up_height: 0.0,
        step_down_height: 0.0,
        sorting_sphere: sphere,
        selection_sphere: sphere,
        lights: played.map(|p| p.lights.clone()).unwrap_or_default(),
        default_anim_id: anim_id,
        default_script_id: played.and_then(|p| p.script).unwrap_or(DataId(0)),
        default_mtable_id: DataId(0),
        default_stable_id: DataId(0),
        default_phstable_id: DataId(0),
        written_order: SetupOrder::default(),
    };
    add_setup(&setup, out)?;
    Ok(setup_id)
}

#[cfg(test)]
mod tests {
    //! Behavior: none (tooling: the AC2 world's statics)
    use super::*;

    /// A static whose collision reaches past its block's east edge has a copy in the block east of
    /// it: the copy's origin is inside that block, and its polygons stand where the static's do in
    /// the world. One wholly inside its block has none.
    #[test]
    fn a_statics_collision_past_its_blocks_edge_is_copied_into_the_next_block_where_it_stands() {
        // A 30 m wall along x, its middle 10 m short of the block's east edge, turned a quarter
        // round: its far end reaches 5 m into the next block east.
        let wall = Collision {
            points: vec![
                Vec3::new(0.0, -15.0, 0.0),
                Vec3::new(0.0, 15.0, 0.0),
                Vec3::new(0.0, 15.0, 4.0),
            ],
            rings: vec![vec![0, 1, 2]],
        };
        let turn = Quat {
            w: std::f32::consts::FRAC_1_SQRT_2,
            x: 0.0,
            y: 0.0,
            z: -std::f32::consts::FRAC_1_SQRT_2,
        };
        let frame = Frame::new(Vec3::new(182.0, 50.0, 10.0), turn);
        let made = copies_beyond((0x40, 0x40), frame, Vec3::new(1.0, 1.0, 1.0), &wall);
        assert_eq!(made.len(), 1, "one block beyond");
        let ((bx, by), at, moved) = &made[0];
        assert_eq!((*bx, *by), (0x41, 0x40));
        assert!(at.origin.x >= 0.0 && at.origin.x < 1.0, "{:?}", at.origin);
        // Every corner stands where the static's does, measured in the world.
        for (p, q) in wall.points.iter().zip(&moved.points) {
            let here = frame.origin.add(crate::ac2_world::rooms::turn(turn, *p));
            let there = at.origin.add(crate::ac2_world::rooms::turn(turn, *q));
            assert!(
                (here.x - (there.x + 192.0)).abs() < 1e-3
                    && (here.y - there.y).abs() < 1e-3
                    && (here.z - there.z).abs() < 1e-3,
                "{here:?} {there:?}"
            );
        }
        let inside = Frame::new(Vec3::new(100.0, 50.0, 10.0), turn);
        assert!(copies_beyond((0x40, 0x40), inside, Vec3::new(1.0, 1.0, 1.0), &wall).is_empty());
    }

    /// Every entity a cell lists is placed or left out with its reason, and listed with what it
    /// became at its own scale. AC2's Forge statue room (`07B80108`) places its statue
    /// (`0x470002D3`) at 1.95 and 1.55, each its own setup at that scale, and the flame of its
    /// torch (`0x470004BC`, which draws nothing of its own) four times as an effect's particles.
    /// An entity of a kind AC2 draws none of, or one naming no place, is left out and listed.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn every_entity_a_cell_lists_is_placed_or_left_out_and_listed_with_what_it_became() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let mut cell = wr.cell(0x07, 0xB8, 0x0108).expect("the statue room");
        let group = cell.entities.as_mut().expect("its objects");
        let listed = group.entities.len();
        assert_eq!(
            listed, 6,
            "the statue twice and its torch's flame four times"
        );
        // A class template's kind, which no cell draws.
        let mut other_kind = group.entities[0].clone();
        other_kind.kind = Some(0x4000_0002);
        let mut nowhere = group.entities[0].clone();
        nowhere.offset = None;
        group.entities.extend([other_kind, nowhere]);
        let mut objects = CellObjects::default();
        let placed = objects
            .of_cell(
                &cell,
                &|v| v,
                &wr,
                &ac2,
                &mut pictures,
                &mut ids,
                &mut out,
                1,
            )
            .expect("made");
        assert_eq!(placed.len(), listed);
        assert_eq!(objects.placed, listed);
        assert_eq!(
            objects.left,
            BTreeMap::from([(NOT_DRAWN_KIND, 1), (NO_PLACE, 1)])
        );
        let became: Vec<(ModelKey, Became, usize)> = objects.became().collect();
        assert_eq!(
            became.iter().map(|r| r.2).sum::<usize>(),
            listed + 2,
            "{became:?}"
        );
        let drawn = |scale: i32| {
            became.iter().find_map(|&(k, b, n)| match b {
                Became::Drawn(setup, _) if k == (0x4700_02D3, [scale; 3]) && n == 1 => Some(setup),
                _ => None,
            })
        };
        for (scale, setup) in [1950, 1550].map(|s| (s, drawn(s).expect("the statue"))) {
            let bytes = &out.0[&setup];
            let s =
                <Setup as dereth_assets::Decode>::decode_payload(setup, bytes).expect("a setup");
            #[allow(clippy::cast_precision_loss)]
            let k = scale as f32 / 1000.0;
            let scales = s.default_scale.expect("scaled");
            assert!(
                scales
                    .iter()
                    .all(|v| (v.x - k).abs() < 1e-3 && (v.z - k).abs() < 1e-3),
                "{scale}: {scales:?}"
            );
        }
        assert!(
            became.iter().any(|&(k, b, n)| k == (0x4700_04BC, [1000; 3])
                && matches!(b, Became::Particles(_))
                && n == 4),
            "{became:?}"
        );
        let table = objects.table();
        assert_eq!(table.lines().count(), 1 + became.len(), "{table}");
        assert!(table.contains("470004BC\t1000,1000,1000\tan effect's particles\t"));
        for why in [NOT_DRAWN_KIND, NO_PLACE] {
            assert!(
                table.contains(&format!(
                    "470002D3\t1000,1000,1000\tleft out: {why}\t-\tfalse\t1"
                )),
                "{table}"
            );
        }
    }

    /// A drawn polygon is drawn as a fan of triangles from its first corner, the picture spread
    /// across each by its corners' coordinates. The hut by the water at 0xB87D (AC2's `0x4700029A`)
    /// has floor and wall triangles that share edges and a plane but not one map of their
    /// coordinates: joined, the picture smeared across the fan. Every polygon of the hut as made
    /// is one map's.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn the_huts_polygons_each_carry_one_map_of_their_pictures_coordinates() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        make_model(
            &wr,
            &ac2,
            0x4700_029A,
            false,
            &mut pictures,
            &mut ids,
            &mut out,
            1,
        )
        .expect("reads")
        .expect("the hut");
        let (mut joined, mut bent) = (0, 0);
        for (id, bytes) in out.0.iter().filter(|(id, _)| id.raw() >> 24 == 0x01) {
            let g = <dereth_assets::GfxObj as dereth_assets::Decode>::decode_payload(*id, bytes)
                .expect("a model");
            let at: std::collections::BTreeMap<u16, &SwVertex> = g
                .vertex_array
                .vertices
                .iter()
                .filter_map(|v| Some((u16::try_from(v.id).ok()?, v)))
                .collect();
            let pos: Vec<[f64; 3]> = (0..=at.keys().max().copied().unwrap_or(0))
                .map(|k| {
                    at.get(&k).map_or([0.0; 3], |v| {
                        [
                            f64::from(v.position.x),
                            f64::from(v.position.y),
                            f64::from(v.position.z),
                        ]
                    })
                })
                .collect();
            let uv: Vec<[f64; 2]> = (0..pos.len())
                .map(|k| {
                    let k = u16::try_from(k).unwrap_or(u16::MAX);
                    at.get(&k)
                        .and_then(|v| v.uvs.first())
                        .map_or([0.0; 2], |&(u, w)| [f64::from(u), f64::from(w)])
                })
                .collect();
            for p in g.polygons.iter().filter(|p| p.vertex_ids.len() > 3) {
                joined += 1;
                let pts: Vec<[f64; 3]> =
                    p.vertex_ids.iter().map(|&i| pos[usize::from(i)]).collect();
                let n = crate::ac2_world::polys::normal(&pts).expect("a flat polygon");
                if !crate::ac2_world::polys::one_map(&p.vertex_ids, &pos, &uv, n) {
                    bent += 1;
                }
            }
        }
        assert!(joined > 0, "some of its triangles are joined");
        assert_eq!(bent, 0, "of {joined} joined polygons");
    }

    /// A strip of `n` triangles over `n + 2` vertices, three floats each, every vertex named.
    fn strip(n: u16) -> Mesh {
        let count = n + 2;
        let mut bytes = Vec::new();
        for k in 0..count {
            for v in [f32::from(k), f32::from(k % 2), 0.0] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let indices: Vec<u16> = (0..n).flat_map(|k| [k, k + 1, k + 2]).collect();
        Mesh {
            vertices: auberean_assets::mesh::VertexArray {
                format: 0x2,
                count: u32::from(count),
                bytes,
                bounds: auberean_primitives::BBox::default(),
            },
            levels: vec![auberean_assets::mesh::DetailLevel {
                fragments: vec![auberean_assets::mesh::Fragment {
                    material: 0,
                    indices: std::sync::Arc::new(indices),
                }],
                ..Default::default()
            }],
            ..Mesh::default()
        }
    }

    /// A mesh over the vertex limit is cut into meshes within it, by its triangles in its order:
    /// every triangle lands in exactly one of them, over the same vertices it named, and the cut
    /// is the same each time it is made. A mesh within the limit is left whole.
    #[test]
    fn a_mesh_over_the_vertex_limit_is_cut_by_its_triangles_the_same_way_each_time() {
        let m = strip(40);
        let cut = cut_to_fit(&m, 10);
        assert!(cut.len() > 1, "{} meshes", cut.len());
        let mut triangles: Vec<[usize; 3]> = Vec::new();
        for (piece, order) in &cut {
            assert!(
                piece.vertices.count as usize <= 10,
                "{}",
                piece.vertices.count
            );
            assert_eq!(piece.vertices.bytes.len(), order.len() * 12);
            for tri in piece.levels[0].fragments[0].indices.as_chunks::<3>().0 {
                triangles.push(tri.map(|i| order[usize::from(i)]));
            }
        }
        let want: Vec<[usize; 3]> = (0..40usize).map(|k| [k, k + 1, k + 2]).collect();
        assert_eq!(triangles, want);
        assert_eq!(cut, cut_to_fit(&m, 10));
        assert_eq!(cut_to_fit(&m, 42).len(), 1);
    }

    /// AC2's four objects drawn by a mesh of more vertices than an AC1 model keeps (the great
    /// tower by the shore at 0x9826, AC2's `0x47003D71`, among them) were left out whole, walls
    /// and all. Each is made, every model within the limit, drawing and colliding; and made
    /// twice, its records are the same.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn objects_over_the_vertex_limit_are_made_in_models_within_it() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let make = |object: u32| {
            let (mut ids, mut out, mut pictures) =
                (Ids::default(), Records::default(), Pictures::default());
            let m = make_model(
                &wr,
                &ac2,
                object,
                false,
                &mut pictures,
                &mut ids,
                &mut out,
                1,
            )
            .expect("reads");
            (m, out)
        };
        for object in [0x4700_3D71, 0x4700_3D96, 0x4700_3D9A, 0x4700_3DC5] {
            let (model, out) = make(object);
            let model = model.unwrap_or_else(|why| panic!("{object:08X}: {why}"));
            assert!(model.collision.is_some(), "{object:08X}");
            assert!(!model.parts.is_empty(), "{object:08X}");
            for id in &model.parts {
                let g = <dereth_assets::GfxObj as dereth_assets::Decode>::decode_payload(
                    *id, &out.0[id],
                )
                .expect("a model");
                assert!(
                    g.vertex_array.vertices.len() <= MAX_VERTICES,
                    "{object:08X}"
                );
                assert!(!g.polygons.is_empty(), "{object:08X}");
            }
            let (again, out_again) = make(object);
            assert_eq!(again.expect("made again").parts, model.parts);
            assert_eq!(out_again.0, out.0, "{object:08X}");
        }
    }

    /// Some of AC2's objects collide by a mesh of their own that AC2 draws at no level. The Arwic
    /// Vault's stairs (AC2's `0x47000258`) are such an object: its torches and the portal at the
    /// top move with its idle, its steps by a collision mesh that stands still, which a body climbs
    /// in AC2. Made, it keeps that mesh's collision as its stairs: a slope from the vault's floor
    /// up past four meters. And an object of nothing but such a mesh (`0x47003C0E`, placed in
    /// AC2's dungeons) is made as its collision alone.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn collision_ac2_draws_at_no_level_is_kept() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let mut made = |object: u32| {
            make_model(
                &wr,
                &ac2,
                object,
                false,
                &mut pictures,
                &mut ids,
                &mut out,
                1,
            )
            .expect("reads")
        };
        let stairs = made(0x4700_0258).expect("the stairs");
        assert_eq!(stairs.made, MADE_MOVING);
        let c = stairs.collision.as_ref().expect("the stairs' collision");
        let (lo, hi) = bounds(c.points.iter().copied());
        assert!(hi.z - lo.z > 4.0, "{lo:?}..{hi:?}");
        let alone = made(0x4700_3C0E).expect("the collision alone");
        assert!(alone.parts.is_empty(), "{:?}", alone.parts);
        assert!(alone.collision.is_some());
    }

    /// The bounds of AC2 object `object` as made, drawn and collided with.
    fn drawn_and_collided(object: u32) -> ((Vec3, Vec3), (Vec3, Vec3)) {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let mut pictures = Pictures::default();
        let m = make_model(
            &wr,
            &ac2,
            object,
            false,
            &mut pictures,
            &mut ids,
            &mut out,
            1,
        )
        .expect("reads")
        .expect("the model");
        let c = m.collision.as_ref().expect("its collision");
        ((m.lo, m.hi), bounds(c.points.iter().copied()))
    }

    fn assert_within_a_meter(((dlo, dhi), (lo, hi)): ((Vec3, Vec3), (Vec3, Vec3))) {
        for (a, b) in [
            (lo.x, dlo.x),
            (lo.y, dlo.y),
            (lo.z, dlo.z),
            (hi.x, dhi.x),
            (hi.y, dhi.y),
            (hi.z, dhi.z),
        ] {
            assert!(
                (a - b).abs() < 1.0,
                "collision {lo:?}..{hi:?}, drawn {dlo:?}..{dhi:?}"
            );
        }
    }

    /// AC2's portal stones (the two-way portal, the one-way portal and the portal pad) are drawn
    /// and keep their collision: a platform a world's portal stands on, and steps a player climbs.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn the_portal_stones_of_ac2_are_drawn_and_keep_their_collision() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        for object in [0x4700_03E9, 0x4700_03E8, 0x4700_0398] {
            let m = make_model(
                &wr,
                &ac2,
                object,
                false,
                &mut pictures,
                &mut ids,
                &mut out,
                1,
            )
            .expect("reads")
            .expect("the model");
            assert!(!m.parts.is_empty(), "{object:08X} draws");
            assert!(m.collision.is_some(), "{object:08X} has no collision");
        }
    }

    /// The Olthoi hive's mound draws one part at its origin and collides with another, a ramp
    /// into its mouth, whose part stands 50 m off. AC2 tests that ramp where its mesh stores it,
    /// under the drawn mound, and so does the converted model: the ramp's mesh and the mound's
    /// share their bounds, 34.5 m across.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_parts_collision_stays_in_the_objects_frame_whatever_its_parts_place() {
        assert_within_a_meter(drawn_and_collided(0x4700_3DEC));
    }

    /// The piece at the middle of the Knorr Lyceum is drawn turned over by its look's scale,
    /// (1, -1, -1); its collision is turned over with it.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn an_objects_collision_takes_its_looks_scale_a_negative_axis_turning_it_over() {
        assert_within_a_meter(drawn_and_collided(0x4700_3C42));
    }

    /// The torch AC2 places about its camps: a pole with a tassel modeled straight out from its
    /// head, a meter long, which AC2's swaying idle hangs. It is made hanging, as the idle first
    /// holds it, the tassel reaching under half a meter out; a tree that sways is still made at
    /// rest.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_torchs_tassel_hangs_as_its_idle_holds_it_and_a_tree_stands_at_rest() {
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let torch = made(0x1F00_0069, &mut ids, &mut out);
        assert_eq!(torch.made, MADE_HUNG);
        assert!(
            torch.lo.x > -0.6,
            "the tassel reaches {} m out",
            -torch.lo.x
        );
        assert!(torch.lo.z < -2.8, "the pole stands whole");
        let tree = made(0x4700_0002, &mut ids, &mut out);
        assert_eq!(tree.made, MADE_AT_REST);
    }

    /// The banners round a camp's cauldron bend as AC2 plays them, which AC1 cannot: they are
    /// frozen in a frame of their idle. A creature AC2 carries about as it plays is left out; a
    /// saddled mount plays as a creature, which the placement leaves out on the ground.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_bending_banner_is_frozen_and_a_creature_carried_about_is_left_out() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let mut make = |object: u32, frozen: bool| {
            if frozen {
                make_frozen(&wr, &ac2, object, &mut pictures, &mut ids, &mut out, 1)
            } else {
                make_model(
                    &wr,
                    &ac2,
                    object,
                    false,
                    &mut pictures,
                    &mut ids,
                    &mut out,
                    1,
                )
            }
            .expect("reads")
        };
        assert_eq!(make(0x4700_0945, false).err(), Some(MOVES_BENDING));
        let banners = make(0x4700_0945, true).expect("frozen");
        assert_eq!(banners.made, MADE_FROZEN);
        assert!(banners.frames.is_none());
        assert_eq!(make(0x4700_03A4, true).err(), Some(MOVES_CARRIED));
        // A saddled mount plays as a creature, and is left out where it stands on the ground.
        assert!(make(0x4700_3DE9, true).is_ok());
        assert!(plays_as_creature(&wr, 0x4700_3DE9));
        assert!(!plays_as_creature(&wr, 0x4700_0945));
    }

    /// The made model of AC2 object `object`.
    fn made(object: u32, ids: &mut Ids, out: &mut Records) -> Model {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        make_model(
            &wr,
            &ac2,
            object,
            false,
            &mut Pictures::default(),
            ids,
            out,
            1,
        )
        .expect("reads")
        .expect("the model")
    }

    /// A signpost in Arwic collides by a mesh of its own whose sides have a corner standing on
    /// another polygon's edge. Every polygon of its collision is convex, each corner on the inner
    /// side of every edge, so a body walking into a side is stopped by it.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_signposts_collision_polygons_are_all_convex() {
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let m = made(0x4700_3D58, &mut ids, &mut out);
        assert!(m.rounds.cylinders.is_empty() && m.rounds.spheres.is_empty());
        let g = decoded(&out, m.collision_part.expect("its collision"));
        assert!(!g.physics_polygons.is_empty());
        for poly in &g.physics_polygons {
            let p: Vec<Vec3> = poly
                .vertex_ids
                .iter()
                .map(|&i| g.vertex_array.vertices[usize::from(i)].position)
                .collect();
            let n = (1..p.len() - 1).fold(Vec3::ZERO, |n, k| {
                n.add(p[k].sub(p[0]).cross(p[k + 1].sub(p[0])))
            });
            for i in 0..p.len() {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                for q in &p {
                    let edge = b.sub(a);
                    assert!(
                        edge.cross(q.sub(a)).dot(n)
                            >= -1e-3 * edge.dot(edge).sqrt() * n.dot(n).sqrt(),
                        "{p:?}"
                    );
                }
            }
        }
    }

    /// A post of AC2's with no physics polygons collides by its setup's upright cylinder, and so
    /// does its converted static.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn an_object_without_physics_polygons_collides_by_its_setups_cylinder() {
        use dereth_assets::Decode;
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let m = made(0x4700_3D32, &mut ids, &mut out);
        assert!(m.collision.is_none());
        assert_eq!(m.rounds.cylinders.len(), 1);
        let id = setup_for(&m, [1000, 1000, 1000], 0.0, &mut ids, &mut out).unwrap();
        let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
        assert_eq!(s.cylspheres, m.rounds.cylinders);
        assert!(s.cylspheres[0].radius > 0.0 && s.cylspheres[0].height > 0.0);
        assert!(!s.has_physics_bsp);
    }

    /// A static with no polygons to collide with keeps its cylinders and spheres, scaled by its
    /// scale's height and raised with it; one with polygons collides by them alone.
    #[test]
    fn a_static_without_polygons_takes_its_cylinders_and_spheres_scaled_by_its_height() {
        use dereth_assets::Decode;
        let rounds = Rounds {
            cylinders: vec![CylSphere {
                low_pt: Vec3::new(0.5, 0.0, 0.0),
                radius: 0.25,
                height: 2.0,
            }],
            spheres: vec![Sphere {
                center: Vec3::new(0.0, 0.0, 1.0),
                radius: 0.5,
            }],
        };
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let m = Model {
            rounds: rounds.clone(),
            ..still(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 2.0))
        };
        let id = setup_for(&m, [2000, 3000, 1500], 0.25, &mut ids, &mut out).unwrap();
        let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
        assert_eq!(
            s.cylspheres,
            vec![CylSphere {
                low_pt: Vec3::new(0.75, 0.0, 0.25),
                radius: 0.375,
                height: 3.0,
            }]
        );
        assert_eq!(
            s.spheres,
            vec![Sphere {
                center: Vec3::new(0.0, 0.0, 1.75),
                radius: 0.75,
            }]
        );
        let mut m = Model {
            rounds,
            ..only_collides()
        };
        m.collision_part =
            Some(collision_model(&wall(), Vec3::new(1.0, 1.0, 1.0), &mut ids, &mut out).unwrap());
        let id = setup_for(&m, [1000, 1000, 1000], 0.0, &mut ids, &mut out).unwrap();
        let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
        assert!(s.cylspheres.is_empty() && s.spheres.is_empty() && s.has_physics_bsp);
    }

    /// A static that collides by cylinders or spheres does not lean: cylinders stand upright, so
    /// it keeps them and stands upright too.
    #[test]
    fn a_static_with_cylinders_or_spheres_does_not_lean() {
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let cylinder = Rounds {
            cylinders: vec![CylSphere {
                low_pt: Vec3::ZERO,
                radius: 0.25,
                height: 1.0,
            }],
            spheres: Vec::new(),
        };
        let sphere = Rounds {
            cylinders: Vec::new(),
            spheres: vec![Sphere {
                center: Vec3::new(0.0, 0.0, 0.5),
                radius: 0.5,
            }],
        };
        let plain = still(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 1.0));
        assert!(plain.leans());
        for rounds in [cylinder, sphere] {
            let m = Model {
                rounds,
                ..still(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 1.0))
            };
            assert!(!m.leans());
            assert!(m
                .sheared(0.3, &mut ids, &mut out)
                .expect("no error")
                .is_none());
        }
    }

    /// A grass mat AC2 grows as a frill (the commonest), leaning along its own y axis: each
    /// vertex of every part is raised by the fall times how far along that axis it stands, and nothing
    /// else of it moves.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_leaning_frill_rises_along_its_y_axis_and_keeps_its_shape_across() {
        use dereth_assets::Decode as _;
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let mut pictures = Pictures::default();
        let m = make_model(
            &wr,
            &ac2,
            0x4700_0006,
            true,
            &mut pictures,
            &mut ids,
            &mut out,
            1,
        )
        .expect("reads")
        .expect("the model");
        assert!(m.reach() > 1.0, "a mat wider than a meter: {}", m.reach());
        let fall = 0.3;
        let leaning = m
            .sheared(fall, &mut ids, &mut out)
            .expect("made")
            .expect("a still frill leans");
        assert_eq!(leaning.parts.len(), m.parts.len());
        let part = |id: DataId| GfxObj::decode_payload(id, &out.0[&id]).expect("reads");
        let mut moved = 0;
        for (a, b) in m.parts.iter().zip(&leaning.parts) {
            let (a, b) = (part(*a), part(*b));
            assert_eq!(a.polygons, b.polygons);
            for (u, v) in a.vertex_array.vertices.iter().zip(&b.vertex_array.vertices) {
                let (p, q) = (u.position, v.position);
                assert_eq!((p.x, p.y), (q.x, q.y));
                assert!((q.z - (p.z + fall * p.y)).abs() < 1e-5, "{p:?} to {q:?}");
                moved += usize::from(p.y.abs() > 0.5);
            }
        }
        assert!(moved > 0, "some of it stands well forward or back");
        assert!(
            leaning.lo.z < m.lo.z,
            "the end behind its origin falls below where it stood"
        );
        assert!((leaning.reach() - m.reach()).abs() < 1e-6);
    }

    #[test]
    fn a_world_point_falls_in_the_ac1_block_holding_it() {
        assert_eq!(ac1_place(0.0, 0.0), Some(((0, 0), (0.0, 0.0))));
        assert_eq!(ac1_place(200.0, 400.0), Some(((1, 2), (8.0, 16.0))));
        assert_eq!(ac1_place(-1.0, 5.0), None);
        assert_eq!(ac1_place(255.0 * 192.0, 5.0), None);
    }

    #[test]
    fn a_model_hands_over_to_no_coarser_level_by_default_and_up_to_two_when_asked() {
        let from = [40.0, 12.0, 40.5, 90.0, 200.0];
        assert!(hand_overs(from.into_iter(), 1).is_empty());
        assert_eq!(hand_overs(from.into_iter(), MAX_LEVELS), vec![12.0, 40.0]);
        assert_eq!(hand_overs(from.into_iter(), 2), vec![12.0]);
    }

    #[test]
    fn a_moving_statics_animation_carries_its_collision_part_still_and_its_places_scaled() {
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let c = wall();
        let unit_part = collision_model(&c, Vec3::new(1.0, 1.0, 1.0), &mut ids, &mut out).unwrap();
        let turned = Quat {
            w: 0.0,
            x: 0.0,
            y: 0.0,
            z: 1.0,
        };
        let m = Model {
            parts: vec![DataId(0x0100_0001)],
            lo: Vec3::new(-1.0, -1.0, 0.0),
            hi: Vec3::new(1.0, 1.0, 2.0),
            xy: 1.5,
            verts: Vec::new(),
            collision: Some(c),
            collision_part: Some(unit_part),
            triangles: 2,
            physics: 2,
            kept: 0.0,
            shown: std::collections::BTreeSet::new(),
            details: BTreeMap::new(),
            made: MADE_MOVING,
            off: 0.0,
            frames: Some(vec![
                vec![Frame::new(Vec3::new(0.0, 0.0, 3.0), Quat::IDENTITY)],
                vec![Frame::new(Vec3::new(0.0, 0.0, 3.0), turned)],
            ]),
            looped: true,
            rounds: Rounds::default(),
            passed: false,
        };
        use dereth_assets::Decode;
        let id = setup_for(&m, [2000, 2000, 2000], 0.0, &mut ids, &mut out).unwrap();
        let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
        assert_eq!(s.parts.len(), 2, "the drawn part and its collision");
        assert_eq!(
            s.placement_frames[&0].frames[0].origin,
            Vec3::new(0.0, 0.0, 6.0)
        );
        let a = s.default_anim_id;
        let anim = dereth_assets::Animation::decode_payload(a, &out.0[&a]).expect("an animation");
        assert_eq!((anim.num_parts, anim.part_frames.len()), (2, 2));
        let f = &anim.part_frames[1].frames;
        assert_eq!(
            f[0].origin,
            Vec3::new(0.0, 0.0, 6.0),
            "its place scaled with it"
        );
        assert_eq!(f[0].rotation, turned);
        assert_eq!(
            f[1],
            Frame::new(Vec3::ZERO, Quat::IDENTITY),
            "its collision stays"
        );
    }

    /// A wall 2 m wide and 2 m high, standing on the origin, as a static's collision.
    fn wall() -> Collision {
        Collision {
            points: vec![
                Vec3::new(-1.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 2.0),
                Vec3::new(-1.0, 0.0, 2.0),
            ],
            rings: vec![vec![0, 1, 2], vec![0, 2, 3]],
        }
    }

    fn decoded(out: &Records, id: DataId) -> GfxObj {
        use dereth_assets::Decode;
        GfxObj::decode_payload(id, &out.0[&id]).expect("a model")
    }

    /// A 2 × 2 × 2 m box standing on the ground, each face turned outward; without its floor, a
    /// hood over open ground.
    fn box_shell(floor: bool) -> Collision {
        let mut rings = vec![
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ];
        if floor {
            rings.push(vec![0, 3, 2, 1]);
        }
        Collision {
            points: vec![
                Vec3::new(-1.0, -1.0, 0.0),
                Vec3::new(1.0, -1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(-1.0, 1.0, 0.0),
                Vec3::new(-1.0, -1.0, 2.0),
                Vec3::new(1.0, -1.0, 2.0),
                Vec3::new(1.0, 1.0, 2.0),
                Vec3::new(-1.0, 1.0, 2.0),
            ],
            rings,
        }
    }

    /// The leaves of a collision model's tree marked solid.
    fn solid_leaves(c: &Collision) -> usize {
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let id = collision_model(c, Vec3::new(1.0, 1.0, 1.0), &mut ids, &mut out).unwrap();
        let g = decoded(&out, id);
        let tree = g.physics_bsp.expect("a tree");
        assert!(
            tree.nodes.iter().any(|n| !n.in_polys.is_empty()),
            "its polygons are still in the tree to be met"
        );
        tree.nodes.iter().filter(|n| n.solid == Some(1)).count()
    }

    #[test]
    fn a_statics_collision_that_closes_round_an_inside_keeps_its_solid_leaves() {
        assert!(solid_leaves(&box_shell(true)) > 0);
    }

    #[test]
    fn a_statics_collision_open_underneath_has_no_solid_leaves_to_reach_the_ground_below() {
        assert_eq!(solid_leaves(&box_shell(false)), 0);
    }

    #[test]
    fn a_statics_collision_is_a_model_of_its_own_made_at_the_statics_size() {
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let id = collision_model(&wall(), Vec3::new(3.7, 3.7, 3.7), &mut ids, &mut out).unwrap();
        let g = decoded(&out, id);
        assert_eq!(g.flags, 1, "collision and nothing drawn");
        assert!(g.polygons.is_empty() && g.physics_bsp.is_some());
        assert_eq!(
            g.physics_polygons.len(),
            1,
            "the wall's two triangles joined"
        );
        let xs: Vec<f32> = g
            .vertex_array
            .vertices
            .iter()
            .map(|v| v.position.x)
            .collect();
        let zs: Vec<f32> = g
            .vertex_array
            .vertices
            .iter()
            .map(|v| v.position.z)
            .collect();
        let span = |v: &[f32]| {
            v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
        };
        assert!((span(&xs) - 7.4).abs() < 1e-4, "{xs:?}");
        assert!((span(&zs) - 7.4).abs() < 1e-4, "{zs:?}");
        // Its box, which AC1 files a static into cells by, is the box at that size.
        let b = g
            .physics_bsp
            .as_ref()
            .and_then(|t| t.nodes.first())
            .and_then(|n| n.sphere);
        assert!(b.is_some_and(|s| s.radius > 4.0), "{b:?}");
    }

    #[test]
    fn a_scaled_statics_setup_scales_its_drawn_parts_and_takes_its_collision_at_its_size() {
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let c = wall();
        let unit_part = collision_model(&c, Vec3::new(1.0, 1.0, 1.0), &mut ids, &mut out).unwrap();
        let m = Model {
            parts: vec![DataId(0x0100_0001)],
            lo: Vec3::new(-1.0, -1.0, 0.0),
            hi: Vec3::new(1.0, 1.0, 2.0),
            xy: 1.5,
            verts: Vec::new(),
            collision: Some(c),
            collision_part: Some(unit_part),
            triangles: 2,
            physics: 2,
            kept: 0.0,
            shown: std::collections::BTreeSet::new(),
            details: BTreeMap::new(),
            made: MADE_STILL,
            off: 0.0,
            frames: None,
            looped: false,
            rounds: Rounds::default(),
            passed: false,
        };
        let unit = |id: DataId, out: &Records| {
            use dereth_assets::Decode;
            Setup::decode_payload(id, &out.0[&id]).expect("a setup")
        };
        let at_one = setup_for(&m, [1000, 1000, 1000], 0.0, &mut ids, &mut out).unwrap();
        let s = unit(at_one, &out);
        assert_eq!(s.parts, vec![DataId(0x0100_0001), unit_part]);
        assert!(s.default_scale.is_none() && s.has_physics_bsp);
        let at_more = setup_for(&m, [3700, 3700, 2000], 0.0, &mut ids, &mut out).unwrap();
        let s = unit(at_more, &out);
        assert_eq!(s.parts.len(), 2);
        assert_ne!(s.parts[1], unit_part, "a collision of its own size");
        let scales = s.default_scale.expect("scaled");
        assert_eq!(
            scales[0],
            Vec3::new(3.7, 3.7, 2.0),
            "the drawn part by the setup"
        );
        assert_eq!(
            scales[1],
            Vec3::new(1.0, 1.0, 1.0),
            "the collision at its size already"
        );
        let g = decoded(&out, s.parts[1]);
        let top = g
            .vertex_array
            .vertices
            .iter()
            .map(|v| v.position.z)
            .fold(f32::MIN, f32::max);
        assert!((top - 4.0).abs() < 1e-4, "its own height scale: {top}");
    }

    /// A still model one part wide, with `lo` and `hi` its box.
    fn still(lo: Vec3, hi: Vec3) -> Model {
        Model {
            parts: vec![DataId(0x0100_0001)],
            lo,
            hi,
            xy: 1.0,
            verts: Vec::new(),
            collision: None,
            collision_part: None,
            triangles: 2,
            physics: 0,
            kept: 0.0,
            shown: std::collections::BTreeSet::new(),
            details: BTreeMap::new(),
            made: MADE_STILL,
            off: 0.0,
            frames: None,
            looped: false,
            rounds: Rounds::default(),
            passed: false,
        }
    }

    #[test]
    fn a_lifted_setup_stands_its_parts_and_its_bounds_that_far_over_its_origin() {
        use dereth_assets::Decode;
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let m = still(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 2.0));
        let id = setup_for(&m, [1000, 1000, 1000], -0.25, &mut ids, &mut out).unwrap();
        let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
        assert_eq!(
            s.placement_frames[&0].frames[0].origin,
            Vec3::new(0.0, 0.0, -0.25)
        );
        assert!((s.sorting_sphere.center.z - 0.75).abs() < 1e-6);
        assert!((s.height - 1.75).abs() < 1e-6);
    }

    /// A drawn static that plays an effect too keeps its parts and starts the effect's script
    /// beside them, with the effect's lights as its own; one that plays none has neither.
    #[test]
    fn a_drawn_static_playing_an_effect_starts_its_script_beside_its_parts() {
        use dereth_assets::Decode;
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let m = still(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 2.0));
        let light = dereth_primitives::records::LightInfo {
            frame: Frame::new(Vec3::new(0.0, 0.0, 1.5), Quat::IDENTITY),
            color_argb: 0xFFFF_8000,
            intensity: 1.0,
            falloff: 6.0,
            cone_angle: 0.0,
        };
        let played = effects::Played {
            script: Some(DataId(0x3300_C000)),
            lights: BTreeMap::from([(0, light)]),
            reach: 1.0,
            systems: 1,
            emitters: 1,
            look: "orange glow".into(),
            lost: "-".into(),
        };
        let id = setup_playing(
            &m,
            [1000, 1000, 1000],
            0.0,
            Some(&played),
            &mut ids,
            &mut out,
        )
        .unwrap();
        let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
        assert_eq!(s.parts, m.parts, "its drawn parts");
        assert_eq!(s.default_script_id, DataId(0x3300_C000));
        assert_eq!(s.lights.get(&0), Some(&light));
        let id = setup_for(&m, [1000, 1000, 1000], 0.0, &mut ids, &mut out).unwrap();
        let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
        assert_eq!(s.default_script_id, DataId(0));
        assert!(s.lights.is_empty());
    }

    /// A still model that draws nothing and collides as [`wall`] does.
    fn only_collides() -> Model {
        let c = wall();
        let (lo, hi) = box_of(&[], &c.points);
        Model {
            parts: Vec::new(),
            xy: reach(&c.points),
            verts: c.points.clone(),
            collision: Some(c),
            physics: 2,
            kept: 0.0,
            ..still(lo, hi)
        }
    }

    #[test]
    fn a_static_that_only_collides_stands_by_its_collisions_box_at_any_scale() {
        use dereth_assets::Decode;
        for (scale, lift) in [(2000, 0.0), (500, 0.0), (1000, 0.0), (3700, -0.25)] {
            let (mut ids, mut out) = (Ids::default(), Records::default());
            let mut m = only_collides();
            let c = wall();
            m.collision_part =
                Some(collision_model(&c, Vec3::new(1.0, 1.0, 1.0), &mut ids, &mut out).unwrap());
            let id = setup_for(&m, [scale; 3], lift, &mut ids, &mut out).unwrap();
            let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
            let k = scale as f32 / 1000.0;
            for sphere in [s.sorting_sphere, s.selection_sphere] {
                let (at, r) = (sphere.center, sphere.radius);
                assert!(
                    [at.x, at.y, at.z, r].iter().all(|v| v.is_finite()),
                    "at {scale}: {sphere:?}"
                );
                for p in &c.points {
                    let d = Vec3::new(p.x * k, p.y * k, p.z * k + lift).sub(at);
                    assert!(
                        d.dot(d).sqrt() <= r + 1e-4,
                        "at {scale}: {sphere:?} leaves out {p:?}"
                    );
                }
                assert!(
                    (r - k * 2.0_f32.sqrt()).abs() < 1e-4,
                    "at {scale}: {sphere:?}"
                );
            }
            assert!(
                (s.height - (2.0 * k + lift)).abs() < 1e-4,
                "at {scale}: {}",
                s.height
            );
        }
    }

    #[test]
    fn a_setup_whose_height_radius_or_sphere_is_not_finite_is_refused_and_not_written() {
        let one = Vec3::new(1.0, 1.0, 1.0);
        // A box of no points, a box too big for its sphere, a height and a radius of no number.
        let mut empty = still(
            Vec3::new(f32::MAX, f32::MAX, f32::MAX),
            Vec3::new(f32::MIN, f32::MIN, f32::MIN),
        );
        empty.parts.clear();
        let huge = still(Vec3::new(-1.0e30, 0.0, 0.0), one);
        let tall = still(Vec3::ZERO, Vec3::new(1.0, 1.0, f32::INFINITY));
        let mut wide = still(Vec3::ZERO, one);
        wide.xy = f32::NAN;
        for (case, m) in [
            ("empty", empty),
            ("huge", huge),
            ("tall", tall),
            ("wide", wide),
        ] {
            for scale in [500, 1000, 2000] {
                let (mut ids, mut out) = (Ids::default(), Records::default());
                let made = setup_for(&m, [scale; 3], 0.0, &mut ids, &mut out);
                assert!(made.is_err(), "{case} at {scale}");
                assert!(out.0.is_empty(), "{case} at {scale}");
            }
        }
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let far = Collision {
            points: vec![
                Vec3::ZERO,
                Vec3::new(1.0e20, 0.0, 0.0),
                Vec3::new(0.0, 1.0e20, 0.0),
            ],
            rings: vec![vec![0, 1, 2]],
        };
        assert!(collision_setup(&far, &mut ids, &mut out).is_err());
        assert!(out.0.keys().all(|id| id.raw() >> 24 != 0x02));
    }

    #[test]
    fn a_model_with_no_corners_covers_its_origin_alone() {
        let empty = only_collides();
        let scale = auberean_primitives::Vec3::new(2.0, 2.0, 2.0);
        let q = auberean_primitives::Quat {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        assert_eq!(footprint_of(&empty, scale, q), (0.0, 0.0, 0.0, 0.0));
        let some = still(Vec3::new(-1.0, -2.0, 0.0), Vec3::new(1.0, 2.0, 1.0));
        assert_eq!(footprint_of(&some, scale, q), (-2.0, -4.0, 2.0, 4.0));
    }

    #[test]
    fn a_scale_keys_by_thousandths() {
        assert_eq!(
            milli(auberean_primitives::Vec3::new(1.0, 0.5, 1.2345)),
            [1000, 500, 1235]
        );
    }

    fn v(x: f32, y: f32, z: f32) -> auberean_primitives::Vec3 {
        auberean_primitives::Vec3::new(x, y, z)
    }

    /// A rotation by `angle` radians about the unit axis `(x, y, z)`.
    fn turn(angle: f32, x: f32, y: f32, z: f32) -> auberean_primitives::Quat {
        let (s, c) = dereth_primitives::num::math::sin_cosf(0.5 * angle);
        auberean_primitives::Quat {
            w: c,
            x: x * s,
            y: y * s,
            z: z * s,
        }
    }

    #[test]
    fn a_turned_scaled_and_moved_transform_splits_back_into_its_parts() {
        for (q, s, o) in [
            (turn(0.3, 0.0, 0.0, 1.0), v(1.0, 1.0, 1.0), v(1.0, 2.0, 3.0)),
            (
                turn(2.9, 0.6, 0.0, 0.8),
                v(2.0, 0.5, 1.5),
                v(-4.0, 0.0, 9.0),
            ),
            (turn(3.1, 1.0, 0.0, 0.0), v(1.0, 1.0, 1.0), v(0.0, 0.0, 0.0)),
            (turn(3.1, 0.0, 1.0, 0.0), v(3.0, 3.0, 3.0), v(0.5, 0.5, 0.5)),
            (
                turn(-3.1, 0.0, 0.0, 1.0),
                v(1.0, 1.0, 1.0),
                v(0.0, 7.0, 0.0),
            ),
        ] {
            let m = Mat4::from_parts(o, q, s);
            let (s2, q2, o2) = split_rigid(&m).expect("a rigid transform");
            let back = Mat4::from_parts(o2, q2, s2);
            for i in 0..4 {
                for j in 0..4 {
                    assert!(
                        (back.0[i][j] - m.0[i][j]).abs() < 1e-5,
                        "{:?} against {:?}",
                        back,
                        m
                    );
                }
            }
            let same = (q.w * q2.w + q.x * q2.x + q.y * q2.y + q.z * q2.z).abs();
            assert!((same - 1.0).abs() < 1e-5, "{q:?} split as {q2:?}");
        }
    }

    #[test]
    fn a_sheared_or_mirrored_transform_is_no_rigid_one() {
        let mut sheared = Mat4::IDENTITY;
        sheared.0[1][0] = 0.5;
        assert!(split_rigid(&sheared).is_none());
        let mirrored = Mat4::from_parts(
            v(0.0, 0.0, 0.0),
            turn(0.0, 0.0, 0.0, 1.0),
            v(-1.0, 1.0, 1.0),
        );
        assert!(split_rigid(&mirrored).is_none());
        let flat = Mat4::from_parts(v(0.0, 0.0, 0.0), turn(0.0, 0.0, 0.0, 1.0), v(1.0, 0.0, 1.0));
        assert!(split_rigid(&flat).is_none());
    }

    #[test]
    fn a_vertex_is_wholly_on_a_bone_its_weights_name_alone_however_often() {
        let on = |bones: [u8; 4], weights: [f32; 4], count: u8| {
            wholly_on(&Influences {
                count,
                bones,
                weights,
            })
        };
        assert_eq!(on([3, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], 1), Some(3));
        assert_eq!(on([3, 3, 0, 0], [0.5, 0.5, 0.0, 0.0], 2), Some(3));
        assert_eq!(on([2, 5, 0, 0], [0.0, 1.0, 0.0, 0.0], 2), Some(5));
        assert_eq!(on([2, 5, 0, 0], [0.4, 0.6, 0.0, 0.0], 2), None, "blended");
        assert_eq!(on([2, 5, 0, 0], [0.0, 0.0, 0.0, 0.0], 2), None, "no weight");
    }

    #[test]
    fn a_carry_skins_a_vertex_by_its_bone_then_carries_it() {
        let palette = vec![Mat4::IDENTITY, Mat4::translation(v(0.0, 0.0, 2.0))];
        let on_one = Influences {
            count: 1,
            bones: [1, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let carry = Carry::Skinned(palette, Mat4::translation(v(10.0, 0.0, 0.0)));
        let (p, _) = carry.vertex(Some(&on_one), v(1.0, 1.0, 1.0), v(0.0, 0.0, 1.0));
        assert_eq!((p.x, p.y, p.z), (11.0, 1.0, 3.0));
        let (p, _) = carry.vertex(None, v(1.0, 1.0, 1.0), v(0.0, 0.0, 1.0));
        assert_eq!(
            (p.x, p.y, p.z),
            (11.0, 1.0, 1.0),
            "with no weights, as stored"
        );
        let whole = Carry::Whole(Mat4::translation(v(0.0, 5.0, 0.0)));
        assert!(whole.differs(&carry).is_infinite());
        assert!(whole.differs(&whole) == 0.0);
    }

    /// Every placed entity of AC2's landblocks AC2's player walks through, by its entities'
    /// ethereal properties, and none whose own placement's properties change that: so whether a
    /// converted static collides is the model's alone.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn the_player_walks_through_323_placed_entities_and_no_placement_changes_that() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        let (mut passed, mut changed) = (0, 0);
        let mut objects = std::collections::BTreeSet::new();
        for bx in 0..255 {
            for by in 0..255 {
                let Some(info) = wr.landblock_info(bx, by) else {
                    continue;
                };
                for e in &info.entities.entities {
                    let Some(object) = e
                        .object
                        .filter(|_| e.kind.is_some_and(|k| DRAWN_KINDS.contains(&k)))
                    else {
                        continue;
                    };
                    let by_model = players_pass(&wr, object, None);
                    let by_placement = players_pass(&wr, object, e.properties.as_ref());
                    changed += usize::from(by_model != by_placement);
                    if by_placement {
                        passed += 1;
                        objects.insert(object);
                    }
                }
            }
        }
        assert_eq!((passed, objects.len(), changed), (323, 31, 0));
    }

    /// An object whose polygons AC2's player walks through is made with none of them, and its
    /// converted static collides with nothing: no physics polygons, cylinders or spheres.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn an_object_the_player_walks_through_in_ac2_collides_with_nothing() {
        use dereth_assets::Decode;
        let dir = auberean_dat::testing::require_target_install();
        let wr = world_records(&dir).expect("the install");
        assert!(players_pass(&wr, 0x4700_164E, None));
        let (mut ids, mut out) = (Ids::default(), Records::default());
        let m = made(0x4700_164E, &mut ids, &mut out);
        assert!(m.passed && m.physics > 0);
        assert!(m.collision.is_none() && m.collision_part.is_none());
        assert_eq!(m.rounds, Rounds::default());
        let id = setup_for(&m, [1000, 1000, 1000], 0.0, &mut ids, &mut out).unwrap();
        let s = Setup::decode_payload(id, &out.0[&id]).expect("a setup");
        assert!(!s.has_physics_bsp && s.cylspheres.is_empty() && s.spheres.is_empty());
        assert_eq!(s.parts, m.parts);
        // A signpost the player does not walk through keeps its own.
        assert!(!players_pass(&wr, 0x4700_3D58, None));
    }
}
