//! Lines of sight: whether a straight line between two places is clear, as a bolt or an arrow
//! flies it.
//!
//! A small sphere is swept from one end toward the other through the collision the body walks in,
//! the camera's own sweep: the cells' walls and floors, the ground, buildings, and the objects that
//! stop a body (a closed door, a tree, a rock), creatures aside. The line is clear when the sphere
//! reaches the far end. It cannot be told with an end on a landblock the world has not loaded, or
//! where the line starts in a room not loaded or gets to one before anything blocks it.
//! Asked to, a line is swept wider, keeping a margin from what would block it, and creatures block
//! it too: each a column as wide as its body and as tall, from its feet.

use std::cell::RefCell;

use dereth_physics::cell::Cell;
use dereth_physics::geom::sphere::Ray;
use dereth_physics::{PhysHandle, PhysicsWorld, Sphere};
use dereth_primitives::{CellId, ObjectId, Position, Vec3};

use crate::frame_hook::{RayHit, RayWhat, SightAsk, SightSeen, WalkSeen, WalkWhy};

/// The radius of the sphere swept along a line of sight, metres: about a bolt's.
pub const SIGHT_RADIUS: f32 = 0.15;

/// How near the far end the sphere must come for the line to be clear, metres.
const REACH: f32 = 0.1;

/// Whether object `id` is in plain sight from `from`, a line from there meeting it at `at`: no
/// wall, floor, ground or shut door comes first, people and creatures aside, as [`Sight::clear`]
/// looks. The line ends just over `at`, so that it does not graze the ground `id` stands on. True
/// where it cannot be told: an end on a landblock not loaded.
#[must_use]
pub fn in_plain_sight(
    world: &PhysicsWorld,
    mover: PhysHandle,
    from: &Position,
    at: &Position,
    id: ObjectId,
) -> bool {
    let start = placed(world, from);
    if !resident(world, &start) || !resident(world, at) {
        return true;
    }
    let cell = start.cell;
    let mut end = Position::new(cell, at.frame);
    end.frame.origin = dereth_physics::math::pos_localtoglobal(&start, at, Vec3::ZERO);
    end.frame.origin.z += SIGHT_RADIUS;
    let Some(t) = world.look_along(
        mover,
        dereth_physics::globals::VIEWER_OBJECT_INFO_STATE,
        Sphere::new(Vec3::ZERO, SIGHT_RADIUS),
        cell,
        &start,
        &end,
    ) else {
        return true;
    };
    dereth_physics::math::distance(&t.sphere_path.curr_pos, &end) <= REACH
        || t.collision_info
            .last_collided_object
            .and_then(|h| world.get(h))
            .is_some_and(|o| o.id == id)
}

/// The world a line of sight is swept through, for one frame, whose bodies the frame also reads.
pub struct Sight<'w> {
    world: RefCell<&'w mut PhysicsWorld>,
    mover: PhysHandle,
}

impl std::fmt::Debug for Sight<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sight").finish_non_exhaustive()
    }
}

impl<'w> Sight<'w> {
    /// Lines of sight through `world`, swept on behalf of `mover` (the player's body, which the
    /// sweep does not collide with).
    pub fn new(world: &'w mut PhysicsWorld, mover: PhysHandle) -> Self {
        Self {
            world: RefCell::new(world),
            mover,
        }
    }

    /// Whether object `id`'s body lets everything pass (ethereal) as the client simulates it: a
    /// door's own animation opens and shuts its body. `None` where the client holds no body for it.
    #[must_use]
    pub fn ethereal(&self, id: ObjectId) -> Option<bool> {
        let world = self.world.try_borrow().ok()?;
        let body = world.by_object_id(id)?;
        world.get(body).map(|o| o.state.is_ethereal())
    }

    /// Whether the straight line from `from` to `to` is clear; `None` when the sweep cannot be
    /// made (no place to start it from), or the line starts in, or gets to, a room or a landblock
    /// that is not loaded.
    #[must_use]
    pub fn clear(&self, from: &Position, to: &Position) -> Option<bool> {
        let mut world = self.world.try_borrow_mut().ok()?;
        // The cell the raised start stands in: indoors, the interior cell holding the point (a
        // metre up may be another room's); outdoors, its land cell.
        let start = placed(&world, from);
        if !resident(&world, &start) || !loaded(&world, from) || !resident(&world, to) {
            return None;
        }
        let start_cell = start.cell;
        // The far end in the start's own space, across landblocks.
        let mut end = *to;
        end.frame.origin = dereth_physics::math::pos_localtoglobal(&start, to, Vec3::ZERO);
        let end = Position::new(start_cell, end.frame);
        let t = world.sweep_sphere(
            self.mover,
            dereth_physics::globals::VIEWER_OBJECT_INFO_STATE,
            Sphere::new(Vec3::ZERO, SIGHT_RADIUS),
            start_cell,
            &start,
            &end,
        )?;
        reaches(&world, &start, &t.sphere_path.curr_pos, &end, to)
    }

    /// The straight line from `from` to `to` as [`Self::clear`] sweeps it, wider by `ask`'s
    /// margin, and, when `ask` says so, blocked by creatures too (those it names aside): whether
    /// it is clear, and where it is first blocked and by which object. `None` where
    /// [`Self::clear`] answers it.
    #[must_use]
    pub fn look(&self, from: &Position, to: &Position, ask: &SightAsk) -> Option<SightSeen> {
        let mut world = self.world.try_borrow_mut().ok()?;
        let start = placed(&world, from);
        if !resident(&world, &start) || !loaded(&world, from) || !resident(&world, to) {
            return None;
        }
        let start_cell = start.cell;
        let mut end = *to;
        end.frame.origin = dereth_physics::math::pos_localtoglobal(&start, to, Vec3::ZERO);
        let end = Position::new(start_cell, end.frame);
        let radius = SIGHT_RADIUS + ask.margin.clamp(0.0, MAX_MARGIN);
        let t = world.sweep_sphere(
            self.mover,
            dereth_physics::globals::VIEWER_OBJECT_INFO_STATE,
            Sphere::new(Vec3::ZERO, radius),
            start_cell,
            &start,
            &end,
        )?;
        let reached = reaches(&world, &start, &t.sphere_path.curr_pos, &end, to)?;
        // The first thing in the way: how far along the line, where, and which object.
        let mut first: Option<(f32, Position, Option<ObjectId>)> = None;
        if !reached {
            let at = t.sphere_path.curr_pos;
            let object = t
                .collision_info
                .last_collided_object
                .and_then(|h| world.get(h))
                .map(|o| o.id);
            first = Some((dereth_physics::math::distance(&start, &at), at, object));
        }
        if ask.creatures {
            let (a, b) = (start.frame.origin, end.frame.origin);
            for (h, o) in world.objects() {
                let creature = o.weenie.as_ref().is_some_and(|w| w.is_creature);
                if h == self.mover || !creature || o.cell.is_none() || ask.except.contains(&o.id) {
                    continue;
                }
                let feet = dereth_physics::math::pos_localtoglobal(&start, &o.position, Vec3::ZERO);
                let Some((along, near)) = column_meets(a, b, feet, o.height(), o.radius() + radius)
                else {
                    continue;
                };
                let metres = along * dereth_physics::math::distance(&start, &end);
                if first.as_ref().is_none_or(|(m, ..)| metres < *m) {
                    let mut at = start;
                    at.frame.origin = near;
                    first = Some((metres, at, Some(o.id)));
                }
            }
        }
        Some(match first {
            None => SightSeen {
                clear: true,
                at: None,
                object: None,
            },
            Some((_, at, object)) => SightSeen {
                clear: false,
                at: Some(at),
                object,
            },
        })
    }
}

impl Sight<'_> {
    fn placed(world: &mut PhysicsWorld, p: &Position) -> Position {
        placed(world, p)
    }

    /// Where a sphere of `radius` swept from `from` to `to` first meets something, and what:
    /// `Some(None)` where it reaches `to`. `None` where [`Self::clear`] answers it.
    #[must_use]
    pub fn ray(&self, from: &Position, to: &Position, radius: f32) -> Option<Option<RayHit>> {
        let mut world = self.world.try_borrow_mut().ok()?;
        let start = placed(&world, from);
        if !resident(&world, &start) || !loaded(&world, from) || !resident(&world, to) {
            return None;
        }
        let mut end = *to;
        end.frame.origin = dereth_physics::math::pos_localtoglobal(&start, to, Vec3::ZERO);
        let end = Position::new(start.cell, end.frame);
        let t = world.sweep_sphere(
            self.mover,
            dereth_physics::globals::VIEWER_OBJECT_INFO_STATE,
            Sphere::new(Vec3::ZERO, radius.clamp(MIN_RAY_RADIUS, MAX_RAY_RADIUS)),
            start.cell,
            &start,
            &end,
        )?;
        if reaches(&world, &start, &t.sphere_path.curr_pos, &end, to)? {
            return Some(None);
        }
        let ci = &t.collision_info;
        let normal = if ci.collision_normal_valid {
            Some(ci.collision_normal)
        } else if ci.contact_plane_valid {
            Some(ci.contact_plane.normal)
        } else {
            None
        };
        // Where the sphere touches: its center less its radius along the surface's normal.
        let mut at = t.sphere_path.curr_pos;
        if let Some(n) = normal {
            let r = radius.clamp(MIN_RAY_RADIUS, MAX_RAY_RADIUS);
            at.frame.origin = Vec3::new(
                at.frame.origin.x - n.x * r,
                at.frame.origin.y - n.y * r,
                at.frame.origin.z - n.z * r,
            );
        }
        let what = match ci.last_collided_object.and_then(|h| world.get(h)) {
            Some(o) => RayWhat::Object(o.id),
            None if terrain_z(&world, &at)
                .is_some_and(|z| (z - at.frame.origin.z).abs() < 0.05) =>
            {
                RayWhat::Ground
            }
            None => RayWhat::Wall,
        };
        Some(Some(RayHit { at, what, normal }))
    }

    /// Whether the body walking straight from `from` to `to` gets there: its own collision walk,
    /// with its step up and step down, and nothing moved. Where it stops short, where and why;
    /// where it gets there across the ground but the ground there lies more than a step below
    /// `to`, a drop. `None` when the walk cannot be made, or either end's landblock or room
    /// has no collision loaded.
    #[must_use]
    pub fn walk(&self, from: &Position, to: &Position) -> Option<WalkSeen> {
        let mut world = self.world.try_borrow_mut().ok()?;
        if !resident(&world, from) || !resident(&world, to) {
            return None;
        }
        let start = Self::placed(&mut world, from);
        let end = Self::placed(&mut world, to);
        // The planner knows the whole dungeon. The body only has the rooms in sight.
        // A missing room would look like a ledge on the way in and clear air on the way out.
        let cells = dereth_physics::CellResolver::new(world.land());
        for p in [start, end] {
            if p.cell.index() >= 0x100 {
                cells.get_visible(p.cell)?;
            }
        }
        let mut t = world.transition(self.mover, &start, &end, false)?;
        if short_on_landing(&t, &start, &end) {
            t = world.transition(self.mover, &t.sphere_path.curr_pos, &end, false)?;
        }
        let at = t.sphere_path.curr_pos;
        let object = t
            .collision_info
            .last_collided_object
            .and_then(|h| world.get(h))
            .map(|o| o.id);
        // The ground under the way it went, every so often: where it falls away by more than a
        // step, the walk goes off a ledge there. Where it went, counted from the start's block.
        let to = dereth_physics::math::pos_localtoglobal(&start, &at, Vec3::ZERO);
        let way = dereth_physics::math::xy_distance(&start, &at);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // LINT-OK: a count
        let samples = (way / WALK_SAMPLE).ceil() as u32;
        let mut last = ground_below(&mut world, self.mover, &start, WALK_STEP);
        for k in 1..=samples {
            #[allow(clippy::cast_precision_loss)] // LINT-OK: a few dozen samples
            let f = (k as f32 / samples as f32).min(1.0);
            let mut p = start;
            p.frame.origin = Vec3::new(
                start.frame.origin.x + (to.x - start.frame.origin.x) * f,
                start.frame.origin.y + (to.y - start.frame.origin.y) * f,
                last.unwrap_or(start.frame.origin.z),
            );
            // The previous sample's height can be below the next room's
            // floor on an uphill ramp. If it is outside all visible rooms,
            // resolve the room at the top of the downward probe instead.
            let mut found = world.adjust_position(&p, Vec3::ZERO);
            if found.and_then(|(_, c)| c).is_none() && p.cell.index() >= 0x100 {
                let mut top = p;
                top.frame.origin.z += WALK_STEP + GROUND_RADIUS;
                found = world.adjust_position(&top, Vec3::ZERO).map(|(mut q, c)| {
                    q.frame.origin.z = p.frame.origin.z;
                    (q, c)
                });
            }
            // A sample past the block's edge is counted from the next block's corner.
            if let Some((q, Some(cell))) = found {
                p = Position::new(cell, q.frame);
            }
            let ground = ground_below(&mut world, self.mover, &p, WALK_STEP);
            match (last, ground) {
                (Some(a), Some(b)) if a - b <= WALK_STEP => last = Some(b),
                (Some(_), _) => {
                    // Off the edge: stop at the last place with ground under it.
                    #[allow(clippy::cast_precision_loss)] // LINT-OK: as above
                    let g = ((k - 1) as f32 / samples as f32).min(1.0);
                    let mut stop = start;
                    stop.frame.origin = Vec3::new(
                        start.frame.origin.x + (to.x - start.frame.origin.x) * g,
                        start.frame.origin.y + (to.y - start.frame.origin.y) * g,
                        last.unwrap_or(start.frame.origin.z),
                    );
                    let stop = placed(&world, &stop);
                    return Some(WalkSeen {
                        clear: false,
                        stop: Some(stop),
                        why: Some(WalkWhy::Drop),
                    });
                }
                (None, g) => last = g,
            }
        }
        if dereth_physics::math::xy_distance(&at, &end) <= WALK_REACH {
            return Some(WalkSeen {
                clear: true,
                stop: None,
                why: None,
            });
        }
        Some(WalkSeen {
            clear: false,
            stop: Some(at),
            why: Some(object.map_or(WalkWhy::Wall, WalkWhy::Object)),
        })
    }

    /// Where the body is put down to stand at `at`, as the client puts a body down: `Some(None)`
    /// where that is more than `within` metres off. `None` when the placement cannot be made, or
    /// `at` is on a landblock or in a room not loaded.
    #[must_use]
    pub fn stand(&self, at: &Position, within: f32) -> Option<Option<Position>> {
        let mut world = self.world.try_borrow_mut().ok()?;
        if !loaded(&world, at) {
            return None;
        }
        let asked = Self::placed(&mut world, at);
        let Some(t) = world.placement_transition(self.mover, &asked) else {
            return Some(None);
        };
        let mut p = t.sphere_path.curr_pos;
        // On the ground under where the body is put: nothing within reach under it, no place.
        let Some(ground) = ground_below(&mut world, self.mover, &p, within) else {
            return Some(None);
        };
        p.frame.origin.z = ground;
        Some((dereth_physics::math::distance(&p, at) <= within).then_some(p))
    }
}

/// A sweep projects its travel onto the slope under the body. Crossing
/// onto a flat landing can use up the sweep a little short of the goal.
/// Try the remaining step on that floor only if nothing blocked the walk.
fn short_on_landing(t: &dereth_physics::Transition, start: &Position, end: &Position) -> bool {
    let at = &t.sphere_path.curr_pos;
    let hit = &t.collision_info;
    at.cell.index() >= 0x100
        && at.cell == end.cell
        && at.frame.origin.z > start.frame.origin.z + REACH
        && (at.frame.origin.z - end.frame.origin.z).abs() < REACH
        && hit.contact_plane_valid
        && !hit.collided_with_environment
        && !hit.collision_normal_valid
        && !hit.sliding_normal_valid
        && hit.last_collided_object.is_none()
        && (WALK_REACH..=WALK_SAMPLE).contains(&dereth_physics::math::xy_distance(at, end))
}

/// The height of the ground under `p`: a small sphere swept down from `above` metres over it to
/// as far below it as a building's floors reach; `None` where it meets nothing.
fn ground_below(
    world: &mut PhysicsWorld,
    mover: PhysHandle,
    p: &Position,
    above: f32,
) -> Option<f32> {
    let mut top = *p;
    top.frame.origin.z += above + GROUND_RADIUS;
    let mut bottom = *p;
    bottom.frame.origin.z -= GROUND_DEPTH;
    let t = world.sweep_sphere(
        mover,
        dereth_physics::globals::VIEWER_OBJECT_INFO_STATE,
        Sphere::new(Vec3::ZERO, GROUND_RADIUS),
        p.cell,
        &top,
        &bottom,
    )?;
    (dereth_physics::math::distance(&t.sphere_path.curr_pos, &bottom) > REACH)
        .then_some(t.sphere_path.curr_pos.frame.origin.z - GROUND_RADIUS)
}

/// The height of the land's own terrain under `p`, outdoors; `None` indoors, or where the land is
/// not at hand.
fn terrain_z(world: &PhysicsWorld, p: &Position) -> Option<f32> {
    let index = u16::try_from(p.cell.0 & 0xFFFF).ok()?;
    if index >= 0x100 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)] // LINT-OK: a cell id's top half is its landblock
    let land = world
        .land()
        .landblock(dereth_primitives::LandblockId((p.cell.0 >> 16) as u16))?;
    let o = p.frame.origin;
    let poly = land.find_terrain_poly(index, o)?;
    let n = poly.plane.normal;
    (n.z.abs() > f32::EPSILON).then(|| -(poly.plane.d + n.x * o.x + n.y * o.y) / n.z)
}

/// Radius of the downward ground probe, metres.
const GROUND_RADIUS: f32 = 0.05;

/// How far under a place a floor is looked for, metres.
const GROUND_DEPTH: f32 = 60.0;

/// How often a straight walk's ground is looked at, metres.
const WALK_SAMPLE: f32 = 1.5;

/// The narrowest and the widest ray, metres.
pub const MIN_RAY_RADIUS: f32 = 0.05;
pub const MAX_RAY_RADIUS: f32 = 0.5;

/// How near its end, across, a straight walk comes to count as getting there, metres.
const WALK_REACH: f32 = 0.3;

/// The most the ground may fall from one look to the next along a straight walk before it is a
/// drop, metres.
const WALK_STEP: f32 = 1.5;

/// The cell `p` stands in, and `p` in it: indoors, the interior cell holding the point; outdoors,
/// its land cell, the place counted from that cell's own landblock where `p` lies past the edge of
/// the block it names.
pub(crate) fn placed(world: &PhysicsWorld, p: &Position) -> Position {
    match world.adjust_position(p, Vec3::ZERO) {
        Some((at, cell)) => Position::new(cell.unwrap_or(at.cell), at.frame),
        None => *p,
    }
}

/// Whether what `p` stands in is loaded: its landblock and, indoors, its room. A dungeon holds only
/// the rooms the player's room sees, so a loaded landblock does not mean that all its rooms are. A
/// point past the edge of the room it names, in no loaded room that one sees, may be in one of
/// those that are not.
fn loaded(world: &PhysicsWorld, p: &Position) -> bool {
    if !resident(world, p) {
        return false;
    }
    if p.cell.index() < 0x100 {
        return true;
    }
    let cells = dereth_physics::CellResolver::new(world.land());
    let Some(room) = cells.get_visible(p.cell) else {
        return false;
    };
    cells
        .find_visible_child_cell(&room, p.frame.origin)
        .is_some()
        || room
            .stab_list()
            .iter()
            .all(|c| c.index() < 0x100 || cells.get_visible(*c).is_some())
}

/// Whether a sphere swept from `start` toward `end`, the place `to` in `start`'s own space, and
/// stopped at `at`, got there. `None` where that cannot be told: it went through a room that is not
/// loaded, or got to a place in one. What stops it in the loaded rooms stops it whatever lies past.
fn reaches(
    world: &PhysicsWorld,
    start: &Position,
    at: &Position,
    end: &Position,
    to: &Position,
) -> Option<bool> {
    if passes_unloaded(world, start, at) {
        return None;
    }
    let reached = dereth_physics::math::distance(at, end) <= REACH;
    (!reached || loaded(world, to)).then_some(reached)
}

/// Whether the straight line from `start` to `at` goes through a doorway into a room that is not
/// loaded. Nothing stops a sphere in there, so what it meets past the doorway cannot be told.
fn passes_unloaded(world: &PhysicsWorld, start: &Position, at: &Position) -> bool {
    let cells = dereth_physics::CellResolver::new(world.land());
    let a = start.frame.origin;
    let b = dereth_physics::math::pos_localtoglobal(start, at, Vec3::ZERO);
    let (mut id, mut gone) = (start.cell, 0.0);
    for _ in 0..MAX_DOORWAYS {
        let Some(Cell::Env { geom, .. }) = cells.get_visible(id) else {
            // Out on the land, whose landblock is loaded or stops the sweep.
            return false;
        };
        let point = dereth_physics::math::globaltolocal(&geom.frame, a);
        let end = dereth_physics::math::globaltolocal(&geom.frame, b);
        let dir = Vec3::new(end.x - point.x, end.y - point.y, end.z - point.z);
        let ray = Ray { point, dir };
        // The first doorway out of this room past the one the line came in by.
        let next = geom
            .portals
            .iter()
            .filter(|p| (p.plane().normal.dot(dir) > 0.0) == p.portal_side)
            .filter_map(|p| Some((p.portal.polygon_hits_ray(&ray, false)?, p.other_cell_id)))
            .filter(|(t, _)| (gone..=1.0).contains(t))
            .min_by(|x, y| x.0.total_cmp(&y.0));
        let Some((t, other)) = next else {
            return false;
        };
        let other = CellId(other);
        if other.index() < 0x100 || other.0 == u32::MAX {
            return false;
        }
        if cells.get_visible(other).is_none() {
            return true;
        }
        (id, gone) = (other, t);
    }
    false
}

/// The most doorways a line is followed through.
const MAX_DOORWAYS: usize = 64;

/// Whether the landblock `p` stands in is loaded.
fn resident(world: &PhysicsWorld, p: &Position) -> bool {
    #[allow(clippy::cast_possible_truncation)] // LINT-OK: a cell id's top half is its landblock
    let block = dereth_primitives::LandblockId((p.cell.0 >> 16) as u16);
    world.land().landblock_resident(block)
}

/// The widest margin a line of sight keeps, metres.
pub const MAX_MARGIN: f32 = 0.5;

/// Where the segment `a`–`b` comes within `reach` of a column standing at `feet`, `height` tall:
/// how far along the segment (0 to 1) it comes nearest, and that point; `None` where it never
/// comes that near.
fn column_meets(a: Vec3, b: Vec3, feet: Vec3, height: f32, reach: f32) -> Option<(f32, Vec3)> {
    // The closest points of the segment and the column's axis, by the usual clamped solve.
    let d1 = [b.x - a.x, b.y - a.y, b.z - a.z];
    let d2 = [0.0, 0.0, height.max(0.0)];
    let r = [a.x - feet.x, a.y - feet.y, a.z - feet.z];
    let dot = |u: [f32; 3], v: [f32; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let (aa, ee, f) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
    let (mut s, mut t);
    if aa <= f32::EPSILON {
        s = 0.0;
        t = if ee <= f32::EPSILON {
            0.0
        } else {
            (f / ee).clamp(0.0, 1.0)
        };
    } else {
        let c = dot(d1, r);
        if ee <= f32::EPSILON {
            t = 0.0;
            s = (-c / aa).clamp(0.0, 1.0);
        } else {
            let bb = dot(d1, d2);
            let denom = aa * ee - bb * bb;
            s = if denom > f32::EPSILON {
                ((bb * f - c * ee) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            t = (bb * s + f) / ee;
            if t < 0.0 {
                t = 0.0;
                s = (-c / aa).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((bb - c) / aa).clamp(0.0, 1.0);
            }
        }
    }
    let p = Vec3::new(a.x + d1[0] * s, a.y + d1[1] * s, a.z + d1[2] * s);
    let q = Vec3::new(feet.x, feet.y, feet.z + d2[2] * t);
    let gap = Vec3::new(p.x - q.x, p.y - q.y, p.z - q.z).magnitude();
    (gap < reach).then_some((s, p))
}

#[cfg(test)]
mod tests {
    use super::column_meets;
    use dereth_primitives::Vec3;

    /// A line passing a column within its reach meets it at the nearest point; one passing above
    /// its top, or wide of it, does not.
    #[test]
    fn a_line_meets_a_column_only_within_its_reach_and_height() {
        let (a, b) = (Vec3::new(0.0, 0.0, 1.0), Vec3::new(10.0, 0.0, 1.0));
        let (along, at) = column_meets(a, b, Vec3::new(4.0, 0.3, 0.0), 2.0, 0.5).expect("it meets");
        assert!((along - 0.4).abs() < 1e-5 && (at.x - 4.0).abs() < 1e-5);
        assert!(
            column_meets(a, b, Vec3::new(4.0, 0.6, 0.0), 2.0, 0.5).is_none(),
            "wide of it"
        );
        assert!(
            column_meets(a, b, Vec3::new(4.0, 0.0, -2.0), 0.5, 0.5).is_none(),
            "under it"
        );
    }
}
