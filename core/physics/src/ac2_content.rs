//! Asheron's Call 2's dungeons, converted to the game's cells: what the game's physics does with
//! their shapes that it never has to with its own. Everything here acts only in a dungeon the
//! world's land marks as converted Asheron's Call 2 content
//! ([`crate::source::LandSource::in_converted_dungeon`]), and never in a dungeon of the game's own: a
//! world without that mark, as every retail world is, moves exactly as the game does.
//!
//! **A head on a ledge.** A body in the air meets a room's walls and floors with two spheres, its
//! feet and its head above them. A floor the feet come down on is a landing. Anything the head
//! touches stops the whole move: a floor it comes down on, as much as a wall, and even a surface
//! it only grazes, moving along it or away from it. A body jumping past the edge of a ledge whose
//! feet just miss the ledge's floor, while its head comes down on that floor or brushes the
//! ledge's side, is stopped there by its head, and so is every move after it: it hangs in the air
//! beside the ledge for good. The game's own ledges are rarely open over a drop, so a body seldom
//! meets one that way. Asheron's Call 2's dungeons are full of them (a ramp spiraling down round
//! an open shaft is one long edge), and its own bodies hang there too on such a jump. In a
//! converted dungeon the head of a body in the air is stopped only by a wall or ceiling it moves
//! into ([`head_meets_walls_only`]), so the body falls on past the edge, its head brushing the
//! corner; and a wall or ceiling it does move into turns it along the surface ([`glance_along`])
//! rather than stopping it, as a wall leaning back over a fall would.
//!
//! **A body on a wall or an edge.** A body in the air whose feet come down on something they
//! cannot land on, a surface too steep to stand on or the very edge of a floor, is stopped there,
//! the whole move refused. A wall that leans back even a little, as a cave's rock does, is such a
//! surface for a body falling down beside it, and a ledge's edge is one for a body falling past
//! it: each step of the fall runs into it, each is stopped, and the body hangs on the wall or the
//! edge. In a converted dungeon the feet meet an edge as the edge it is, not as the floor beyond it
//! ([`edge_normal`]), and glance off what they could not land on, the move kept but for the part
//! of it running into the surface ([`glance`]): the body slides down the wall, or off the edge,
//! and falls on.
//!
//! **A body on an edge.** Feet coming down on a floor land on it even where they only touch its
//! edge, the body's middle past it: perched there, every step it takes is refused, back onto the
//! floor as much as off it, because the ground under each is looked for straight down and the
//! edge is not straight down. In a converted dungeon feet landing on a floor's very edge stand on
//! the floor, just inside its edge ([`onto_floor`]), where the body walks as anywhere else, and as
//! anywhere else cannot walk off.

use dereth_primitives::{CellId, Vec3};

use crate::geom::{BspTree, Polygon, Sphere};
use crate::math::V3;
use crate::source::LandSource;
use crate::transition::{Transition, TransitionState};

/// Whether the head of a body in the air, its feet touching nothing in `cell`'s room, is stopped
/// only by a wall or ceiling of the room it moves into, and goes on past the room's floors and
/// past whatever it only grazes: in a converted dungeon only.
#[must_use]
pub fn head_meets_walls_only(land: &dyn LandSource, cell: CellId) -> bool {
    land.in_converted_dungeon(cell)
}

/// Whether `polygon` is a floor to a body whose up is `up` (both in the polygon's frame): a
/// surface it could stand on, at a world's `walkable_z`.
#[must_use]
pub fn is_floor(polygon: &Polygon, up: Vec3, walkable_z: f32) -> bool {
    polygon.plane.normal.dot(up) >= walkable_z
}

/// Whether a body in the air glances off what its feet meet and cannot land on: in a converted
/// dungeon only.
#[must_use]
pub fn glances_off(land: &dyn LandSource, cell: CellId) -> bool {
    land.in_converted_dungeon(cell)
}

/// The way a sphere centered at `center` meets `polygon` (both in the polygon's frame) where the
/// center lies beyond the polygon's edges: from the nearest point of its edges to the center.
/// `None` where the center lies over the polygon itself, which it meets along its normal.
#[must_use]
pub fn edge_normal(polygon: &Polygon, center: Vec3) -> Option<Vec3> {
    let n = polygon.plane.normal;
    let over = center.sub(n.mul(polygon.plane.dot_point(center)));
    let count = polygon.vertices.len();
    let inside = (0..count).all(|k| {
        let (a, b) = (polygon.vertices[k], polygon.vertices[(k + 1) % count]);
        n.cross(b.sub(a)).dot(over.sub(a)) >= 0.0
    });
    if inside {
        return None;
    }
    let mut out = center.sub(nearest_on_edges(polygon, center)?);
    if out.normalize_check_small() {
        None
    } else {
        Some(out)
    }
}

/// The point of `polygon`'s edges nearest `point`.
fn nearest_on_edges(polygon: &Polygon, point: Vec3) -> Option<Vec3> {
    let count = polygon.vertices.len();
    (0..count)
        .map(|k| {
            let (a, b) = (polygon.vertices[k], polygon.vertices[(k + 1) % count]);
            let e = b.sub(a);
            let along = (point.sub(a).dot(e) / e.mag2().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
            a.add(e.mul(along))
        })
        .min_by(|p, q| point.sub(*p).mag2().total_cmp(&point.sub(*q).mag2()))
}

/// A body in the air whose feet came down on a surface (or a surface's edge) and found nothing
/// to land on there, in a converted dungeon: [`glance_along`] the surface. `None` anywhere else,
/// or for a surface that faces down over the body, which stops it as the game does.
pub fn glance(land: &dyn LandSource, t: &mut Transition) -> Option<TransitionState> {
    let n = t.sphere_path.step_up_normal;
    if n.z <= 0.0 {
        return None;
    }
    if !land.in_converted_dungeon(t.sphere_path.check_pos.cell) {
        return None;
    }
    glance_along(t, n)
}

/// The body's move kept but for the part of it running into the surface whose normal (in the
/// world) is `normal`; `Slid`. `None` when the move does not run into it.
pub fn glance_along(t: &mut Transition, normal: Vec3) -> Option<TransitionState> {
    let sphere = t.sphere_path.global_sphere[0].center;
    let curr = t.sphere_path.global_curr_center[0];
    let moved = t
        .sphere_path
        .curr_to_check_block_offset()
        .add(sphere.sub(curr));
    let into = moved.dot(normal);
    if into >= 0.0 {
        return None;
    }
    t.sphere_path.add_offset_to_check_pos(normal.mul(-into));
    t.collision_info.set_collision_normal(normal);
    Some(TransitionState::Slid)
}

/// How far inside a floor's edge feet landing on the edge stand, meters.
const INSIDE_EDGE: f32 = 0.05;

/// Whether feet landing on a floor's very edge stand on the floor: in a converted dungeon only.
#[must_use]
pub fn lands_on_edges(land: &dyn LandSource, cell: CellId) -> bool {
    land.in_converted_dungeon(cell)
}

/// Where feet `feet` that landed on `floor`, a polygon of `tree`, stand: the step along the floor
/// that brings their center over it, just inside its nearest edge, when the center lies over no
/// floor of the tree it rests on (one facing up more than `allowance` along `up`); `None` when it
/// lies over one. All in the tree's frame.
#[must_use]
pub fn onto_floor(
    tree: &BspTree,
    floor: &Polygon,
    feet: &Sphere,
    up: Vec3,
    allowance: f32,
) -> Option<Vec3> {
    let center = feet.center;
    let rests_over = |p: &Polygon| {
        p.plane.normal.dot(up) > allowance
            && p.plane.dot_point(center).abs() <= feet.radius + INSIDE_EDGE
            && edge_normal(p, center).is_none()
    };
    if tree.polygons.iter().any(rests_over) {
        return None;
    }
    let over = center.sub(floor.plane.normal.mul(floor.plane.dot_point(center)));
    let to = nearest_on_edges(floor, over)?.sub(over);
    let length = to.mag2().sqrt();
    (length > f32::EPSILON).then(|| to.mul((length + INSIDE_EDGE) / length))
}
