//! Where a character of another world stands in this one: the two may differ in what stands there,
//! so its own height is a wish, and what this world has under it decides.

use dereth_network_protocol::phase::is_outdoors;
use dereth_physics::{is_valid_walkable, PhysHandle, PlaneExt, Sphere};
use dereth_primitives::num::math;
use dereth_primitives::space::{Frame, Quat, Vec3};
use dereth_primitives::{CellId, Position as PPosition};

use super::motion::{arc, carried, in_step, moves, Place};
use super::phantom::Phantom;
use crate::physics::phys_ext;
use crate::World;

/// How far above a character's own height the building test looks, so that the point is inside a
/// building's room rather than on its floor; and how far above it a surface may be and still be
/// the one it stands on here.
const ABOVE_GROUND: f32 = 0.5;

/// The radius of the sphere dropped to find what a phantom stands on, in meters: small, so that it
/// meets nothing beside the spot.
const PROBE_RADIUS: f32 = 0.2;

/// Nearer than this to this world's ground, in meters, a place is on it.
const ON_GROUND: f32 = 0.05;

/// How far down from its own height what a phantom stands on is looked for, in meters: past that it
/// stands on the land.
pub(super) const MOST_DROP: f32 = 10.0;

/// How far apart, in meters, the places are that are looked at along the way a moving character has
/// gone on since it was where its state says.
const LOOK_AHEAD: f64 = 2.0;

/// How many places along that way are looked at for one state, at most: what is farther on is left
/// for the next state. Sixteen meters carry a runner on for the second a state is late at most for
/// one shown it afresh, and the fastest for nine tenths of it.
const MOST_AHEAD: f64 = 8.0;

/// How many times the world looks down for what phantoms stand on, all of them together, each time
/// one whatever it finds: at once, and then a second. Hundreds of them walking a city's roofs and
/// bridges use a small part of it; a phantom on the land needs none.
const LOOK_DOWN: (f32, f32) = (1_000.0, 1_000.0);

/// Where a phantom stands here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Spot {
    pub at: PPosition,
    /// Whether the ground it stands on is ground a body walks.
    pub walkable: bool,
    /// Which way up this world's land faces there, when it stands on the land; none on anything
    /// else (a roof, a bridge, a floor), which is taken as level.
    pub land: Option<Vec3>,
}

/// What is left of the times the world may look down for what phantoms stand on.
#[derive(Debug)]
pub(super) struct LookDown {
    left: f32,
    at: f64,
}

impl Default for LookDown {
    fn default() -> Self {
        Self {
            left: LOOK_DOWN.0,
            at: 0.0,
        }
    }
}

impl LookDown {
    #[allow(clippy::cast_possible_truncation)] // clamped to a few seconds
    fn has(&mut self, t: f64) -> bool {
        let since = (t - self.at).clamp(0.0, 10.0) as f32;
        self.at = t;
        self.left = (self.left + since * LOOK_DOWN.1).min(LOOK_DOWN.0);
        self.left > 0.0
    }
}

/// Where the latest state of `p` puts it here, if anywhere: worked out once for each state, and only
/// in a block this world holds already. `mover` as for [`spot`].
pub(super) fn spot_of(w: &mut World, t: f64, p: &mut Phantom, mover: PhysHandle) -> Option<Spot> {
    if let Some(known) = p.spot {
        return known;
    }
    let place = Place::of(p.state.as_ref()?);
    if let Some(place) = place {
        if !w
            .physics
            .land()
            .landblock_resident(CellId(place.cell).landblock())
        {
            return None;
        }
    }
    let spot = place.and_then(|place| spot(w, t, place, mover));
    p.spot = Some(spot);
    spot
}

/// Where the character of `p` is by `t`, as late as its motion is shown here, from `at`, where its
/// latest state puts it here: while it moves on ground a body walks outdoors, that place carried on
/// by its motion, at the speed the client moves a body by it and along the arc its turn carries it
/// on, facing as far round, for as long as its character has gone on since ([`Phantom::gone_on`]),
/// standing on what this world has there, as far as a body walks that way: looked at every
/// [`LOOK_AHEAD`], no farther than the last place before one this world shows it nowhere, or that no
/// body walks to (past an edge, or over ground too steep).
pub(super) fn aimed(w: &mut World, t: f64, p: &Phantom, at: Spot, mover: PhysHandle) -> Spot {
    let Some(state) = p
        .state
        .as_ref()
        .filter(|s| at.walkable && s.grounded && moves(&s.motion) && is_outdoors(s.cell))
    else {
        return at;
    };
    let secs = p.gone_on(t);
    let (spin, velocity) = (p.spin(), p.velocity(state.heading));
    let speed = math::hypot(velocity.0, velocity.1);
    let most = LOOK_AHEAD * MOST_AHEAD;
    let secs = if speed * secs > most {
        most / speed
    } else {
        secs
    };
    let looks = (speed * secs / LOOK_AHEAD).ceil().min(MOST_AHEAD);
    let mut last = at;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few
    for i in 1..=looks.max(1.0) as u32 {
        let secs = secs * f64::from(i) / looks.max(1.0);
        let (de, dn) = arc(velocity, spin, secs);
        let ahead = carried(state, de, dn).and_then(|mut s| {
            s.heading = (state.heading + spin * secs).rem_euclid(360.0);
            Place::of(&s)
        });
        let there = ahead.and_then(|ahead| {
            if last.land.is_some() {
                on_land(w, ahead)
            } else {
                spot(w, t, ahead, mover)
            }
        });
        match there.filter(|there| there.walkable && in_step(&last.at, &there.at)) {
            Some(there) => last = there,
            None => break,
        }
    }
    last
}

/// Where a character of another world standing at `place` stands in this world, if anywhere.
///
/// Outdoors, at its own height where this world has something there to stand on (a roof, a bridge,
/// a ledge) within [`MOST_DROP`] under it, else on this world's land, and never below it; nowhere
/// when that spot, at that height, is inside a building's room of this world. Indoors, at its own
/// height in the room of this world that holds the spot (its own, or one its own sees), outdoors
/// when it is past a door of its room; nowhere when none does. `mover` is a local body the drop
/// that finds the surface is made for (it meets nothing of it). `t` is the time.
pub(super) fn spot(w: &mut World, t: f64, place: Place, mover: PhysHandle) -> Option<Spot> {
    // A house's cells are its owners': no phantom is shown in one.
    spot_anywhere(w, t, place, mover).filter(|s| !fenced(w, s.at.cell.0))
}

/// Whether `cell` is one the game fences for a house (its restriction object names the house):
/// kept out of phasing both ways, as a block its operator keeps out is.
pub(super) fn fenced(w: &World, cell: u32) -> bool {
    w.physics.cell_restriction(CellId(cell)).is_some()
}

/// [`spot`], wherever it is.
fn spot_anywhere(w: &mut World, t: f64, place: Place, mover: PhysHandle) -> Option<Spot> {
    let place = if is_outdoors(place.cell) {
        place
    } else {
        let room = room_of(w, &place)?;
        if !is_outdoors(room.cell) {
            return Some(Spot {
                at: room.position(),
                walkable: true,
                land: None,
            });
        }
        room
    };
    let land = on_land(w, place)?;
    let ground = land.at.frame.origin.z;
    let over = place.at.z - ground;
    if over < ON_GROUND {
        return Some(land);
    }
    let own = |z: f32, walkable: bool| {
        let mut at = land.at;
        at.frame.origin.z = z;
        Spot {
            at,
            walkable,
            land: None,
        }
    };
    if !w.federation.phase.look_down.has(t) {
        // It is told as it says, but never far up in the air.
        return Some(if over <= MOST_DROP {
            own(place.at.z, true)
        } else {
            land
        });
    }
    let found = stands_on(w, mover, &place, ground);
    w.federation.phase.look_down.left -= 1.0;
    Some(match found {
        Some((z, walkable)) if z - ground >= ON_GROUND => own(z, walkable),
        _ => land,
    })
}

/// Where a character of another world standing at the outdoor `place` stands on this world's land:
/// none where the land is not loaded, or inside a building's room at the character's height.
pub(super) fn on_land(w: &World, place: Place) -> Option<Spot> {
    let cell = CellId(place.cell);
    let land = w.physics.land();
    // Only what the world holds already: a phantom loads nothing; and nothing a house fences.
    if !land.landblock_resident(cell.landblock()) || fenced(w, place.cell) {
        return None;
    }
    let block = land.landblock(cell.landblock())?;
    let plane = block.find_terrain_poly(cell.index(), place.at)?.plane;
    let mut at = place.at;
    if !plane.set_height(&mut at) {
        return None;
    }
    let inside = empyrean_entity::Position::from_components(
        cell.0,
        at.x,
        at.y,
        place.at.z.max(at.z) + ABOVE_GROUND,
        0.0,
        0.0,
        0.0,
        1.0,
        false,
    );
    if phys_ext::is_env_cell(CellId(crate::entity::position_extensions::get_cell(
        w, &inside,
    ))) {
        return None;
    }
    Some(Spot {
        at: PPosition::new(cell, Frame::new(at, place.rotation)),
        walkable: is_valid_walkable(plane.normal),
        land: Some(plane.normal),
    })
}

/// The indoor `place` in the room that holds it: its own, one its own sees, or the outdoor cell
/// past its room's door; none when none does, or the world does not hold its room.
fn room_of(w: &World, place: &Place) -> Option<Place> {
    let mut up = place.position();
    up.frame.origin.z += ABOVE_GROUND;
    let (at, cell) = w.physics.adjust_position(&up, Vec3::default())?;
    let mut to = at.frame.origin;
    to.z = place.at.z;
    Place::new(cell?.0, to, place.rotation)
}

/// What a small sphere dropped from [`ABOVE_GROUND`] over the outdoor `place`'s own height comes to
/// rest on: the first surface it meets within [`MOST_DROP`] (a
/// roof, a bridge, a fixed object, the land), as the camera's own sweep meets them, creatures
/// aside, with its height and whether it is ground a body walks; its own height when the sphere is
/// held where it starts; none when it meets nothing, or the drop cannot be made. `ground` is this
/// world's land there.
fn stands_on(w: &mut World, mover: PhysHandle, place: &Place, ground: f32) -> Option<(f32, bool)> {
    let own = place.at.z;
    let cell = CellId(place.cell);
    let at = |z: f32| {
        PPosition::new(
            cell,
            Frame::new(Vec3::new(place.at.x, place.at.y, z), Quat::IDENTITY),
        )
    };
    let from = at(own + ABOVE_GROUND + PROBE_RADIUS);
    let to = at(ground.max(own - MOST_DROP) + PROBE_RADIUS - ON_GROUND);
    let start = w
        .physics
        .adjust_position(&from, Vec3::default())
        .and_then(|(_, c)| c);
    let swept = start.and_then(|start| {
        w.physics.sweep_sphere(
            mover,
            dereth_physics::globals::VIEWER_OBJECT_INFO_STATE,
            Sphere::new(Vec3::default(), PROBE_RADIUS),
            start,
            &from,
            &to,
        )
    });
    let swept = swept?;
    let center = swept.sphere_path.curr_pos.frame.origin.z;
    let down = from.frame.origin.z - center;
    if down < ON_GROUND {
        // Held where it starts: it stands in something here, at its own height.
        return Some((own, true));
    }
    let c = &swept.collision_info;
    let met = c
        .collision_normal_valid
        .then(|| is_valid_walkable(c.collision_normal));
    if met.is_none() && center - to.frame.origin.z < 0.001 {
        // It came all the way down and met nothing.
        return None;
    }
    let walkable = met.unwrap_or(true);
    // The sphere rests on the surface where it touches it: right under its center on a level one,
    // a little to the side on a slope, whose height under the center is the radius over the
    // normal's rise.
    let rise = if met == Some(true) {
        c.collision_normal.z
    } else {
        1.0
    };
    Some((center - PROBE_RADIUS / rise, walkable))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Divergence: V-phasing
    ///
    /// The world looks down for what phantoms stand on a thousand times at once and a thousand in
    /// a second, each time one whatever it finds: what is not used is not saved.
    #[test]
    fn the_world_looks_down_only_so_often_in_a_second() {
        let mut down = LookDown::default();
        for _ in 0..1_000 {
            assert!(down.has(100.0));
            down.left -= 1.0;
        }
        assert!(!down.has(100.0), "a thousand at once");
        assert!(down.has(100.002), "two back in two thousandths of a second");
        assert!(down.has(900.0));
        assert!((down.left - LOOK_DOWN.0).abs() < 1e-3, "{}", down.left);
    }
}
