//! What the client does for a world converted from Asheron's Call 2 that the game's own worlds
//! never need. Everything here acts only on converted land, a land laid on a grid finer than the
//! game's ([`gentles_the_slope`]), and never on the game's own: every retail world's land is on
//! the game's grid, and its camera follows the slope exactly as the game's does.
//!
//! **The camera on AC2's ground.** With align to slope on, the game's camera leans with the
//! ground: it lays the way ahead into the plane the body stands on, so it looks up a hill and down
//! into a valley. On the game's own land a slope runs unbroken across a 24 m cell, and the camera
//! leans a few times a hill. AC2's land, converted, is laid on squares a third of that, each
//! tilted its own way, and its ground is bumpy at that scale: running over it, the camera pitched
//! with every square, up and down by several degrees a second. On converted land the camera
//! follows the slope gentled ([`GentleSlope`]): a rise of less than [`GENTLE_DEAD_ZONE`] is not
//! followed at all, and the rest is eased into, so the camera still looks up a real hill but no
//! longer bobs over the bumps.
//!
//! **Art packs on AC2's ground.** An art pack lays its ground by the game's terrain types, and
//! converted land gives those types grounds of its own. A pack is drawn only on a land it is made
//! for ([`dereth_assets::art_pack::Land`]), and the land a world is drawn on is told by its grid
//! ([`art_pack_land`]): converted land is New Dereth's, any other the game's own.

use dereth_assets::art_pack::Land;
use dereth_primitives::land_grid::LandGrid;
use dereth_primitives::num::math;
use dereth_primitives::Vec3;

/// How much of the rise of the way ahead a gentled camera leaves out before it follows it,
/// radians: about 7 degrees, the tilt of AC2's bumps.
pub const GENTLE_DEAD_ZONE: f32 = 0.12;
/// How quickly a gentled camera's lean follows the ground, a share of the way a second: about a
/// second to settle on a new slope.
pub const GENTLE_EASE: f32 = 1.5;

/// Whether the camera follows the slope gentled on `grid`'s land: on a land laid on a grid finer
/// than the game's, which is converted Asheron's Call 2 land.
#[must_use]
pub fn gentles_the_slope(grid: &LandGrid) -> bool {
    is_converted_land(grid)
}

/// Whether `grid`'s land is converted Asheron's Call 2 land: laid on a grid finer than the game's.
#[must_use]
pub fn is_converted_land(grid: &LandGrid) -> bool {
    grid.vertices_per_cell > 1
}

/// The land a world laid on `grid` is, as art packs name lands: New Dereth's on converted land,
/// the game's own on any other.
#[must_use]
pub fn art_pack_land(grid: &LandGrid) -> Land {
    if is_converted_land(grid) {
        Land::NewDereth
    } else {
        Land::Game
    }
}

/// The land the world `store` holds is laid on ([`art_pack_land`]), as its region says; the game's
/// own where the region will not read.
#[must_use]
pub fn art_pack_land_of(store: &dereth_dat::RetailDatStore) -> Land {
    dereth_world_data::landblock::load_region(store)
        .map_or(Land::Game, |r| art_pack_land(&r.land_defs.land_grid()))
}

/// The slope a camera on converted land follows ([`GentleSlope::follow`]) in place of the ground
/// it stands on: the first [`GENTLE_DEAD_ZONE`] of the rise of the way ahead left out, and the rest
/// eased into at [`GENTLE_EASE`], the way ahead's own heading kept at once.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GentleSlope {
    /// The rise shown, radians; `None` before the first.
    shown: Option<f32>,
}

impl GentleSlope {
    /// The way ahead to look along this frame for the slope-laid way ahead `ahead` (its height its
    /// rise), `dt` seconds after the last.
    pub fn follow(&mut self, ahead: Vec3, dt: f32) -> Vec3 {
        let flat = math::hypotf(ahead.x, ahead.y);
        if flat < 1e-6 {
            return ahead;
        }
        let rise = math::atan2f(ahead.z, flat);
        let wanted = rise.signum() * (rise.abs() - GENTLE_DEAD_ZONE).max(0.0);
        let shown = match self.shown {
            Some(s) => s + (wanted - s) * (1.0 - math::expf(-GENTLE_EASE * dt.max(0.0))),
            None => wanted,
        };
        self.shown = Some(shown);
        let c = math::cosf(shown);
        Vec3::new(ahead.x / flat * c, ahead.y / flat * c, math::sinf(shown))
    }
}

/// The way ahead a camera follows: `ahead` gentled where it has a [`GentleSlope`], as it is
/// otherwise.
pub fn follow_slope(gentle: &mut Option<GentleSlope>, ahead: Vec3, dt: f32) -> Vec3 {
    match gentle {
        Some(g) => g.follow(ahead, dt),
        None => ahead,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{target, CameraManager, CameraState, CameraTick, PivotState};
    use dereth_primitives::frame::V3 as _;
    use dereth_primitives::{CellId, Frame, ObjectId, Position, Quat};

    const FRAME: f32 = 1.0 / 30.0;

    // Oracle: the gentled follow's own contract, checked by running it.
    // A bump under the dead zone shows level; a steady hill past it is followed less the dead
    // zone, eased in over about a second; the way ahead's heading is kept at once.
    #[test]
    fn a_gentled_slope_follow_ignores_small_bumps_and_eases_onto_a_hill() {
        let rise = |deg: f32| {
            let r = deg.to_radians();
            Vec3::new(0.0, math::cosf(r), math::sinf(r))
        };
        let shown = |v: Vec3| math::atan2f(v.z, math::hypotf(v.x, v.y)).to_degrees();
        let mut g = GentleSlope::default();
        assert!(shown(g.follow(rise(5.0), FRAME)).abs() < 1e-4);
        let first = shown(g.follow(rise(20.0), FRAME));
        assert!(first > 0.0 && first < 2.0, "{first}");
        let mut last = first;
        for _ in 0..90 {
            last = shown(g.follow(rise(20.0), FRAME));
        }
        let want = 20.0 - GENTLE_DEAD_ZONE.to_degrees();
        assert!((last - want).abs() < 0.3, "{last} against {want}");
        let east = g.follow(Vec3::new(0.94, 0.0, 0.34), FRAME);
        assert!(east.y.abs() < 1e-6 && east.x > 0.0, "{east:?}");
    }

    /// The camera's pitch each frame, degrees, over five seconds of running north-east at 4 m/s
    /// (facing north) across ground tilted up and down by `tilt` degrees, each tilt for 4 m (as
    /// AC2's squares are), on a land laid on `grid`.
    fn pitches_running_over_bumps(grid: &LandGrid, tilt: f32) -> Vec<f32> {
        let player = ObjectId(0x5000_0001);
        let mut cm = CameraManager::new();
        let _state = CameraState::new(
            &mut cm,
            player,
            CameraTick {
                now: 0.0,
                fps: 30.0,
                mouse_turning: false,
                player_heading: Some(0.0),
            },
        );
        cm.gentle_slope = gentles_the_slope(grid).then(GentleSlope::default);
        assert_ne!(cm.target_status & target::ALIGN_WITH_PLANE, 0);
        let cell = CellId(0xA9B4_0001);
        let way = std::f32::consts::FRAC_1_SQRT_2;
        let mut origin = Vec3::new(20.0, 20.0, 50.0);
        let mut run = 0.0_f32;
        let mut eye = Position::new(cell, Frame::new(origin, Quat::IDENTITY));
        let mut now = 0.0;
        let mut pitches = Vec::new();
        for _ in 0..150 {
            let r = if (run / 4.0).floor() % 2.0 == 0.0 {
                tilt
            } else {
                -tilt
            }
            .to_radians();
            let (sin, cos) = (math::sinf(r), math::cosf(r));
            let pivot = PivotState {
                position: Position::new(cell, Frame::new(origin, Quat::IDENTITY)),
                part_position: None,
                velocity: Vec3::new(4.0 * way, 4.0 * way, 0.0),
                in_contact: true,
                contact_normal: Vec3::new(-sin * way, -sin * way, cos),
            };
            now += f64::from(FRAME);
            eye = cm.update_camera(eye, &pivot, None, now);
            let forward = dereth_physics::math::localtoglobalvec(
                dereth_physics::math::l2g(eye.frame.rotation),
                Vec3::new(0.0, 1.0, 0.0),
            );
            pitches.push(math::asinf(forward.z.clamp(-1.0, 1.0)).to_degrees());
            let step = 4.0 * FRAME;
            run += step;
            origin = origin.add(Vec3::new(step * way, step * way, step * sin / cos));
        }
        pitches
    }

    /// The most the pitch moves from one frame to the next after the first second, and the widest
    /// it swings over that time, degrees.
    fn bob(pitches: &[f32]) -> (f32, f32) {
        let settled = &pitches[30..];
        let step = settled
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        let low = settled.iter().copied().fold(f32::MAX, f32::min);
        let high = settled.iter().copied().fold(f32::MIN, f32::max);
        (step, high - low)
    }

    /// Running over converted land's bumps (5 degrees up, then down, every 4 m), the camera keeps
    /// its pitch within a degree and moves it by at most a tenth of a degree a frame; the game's
    /// slope follow, on the same ground, swings it by several degrees.
    ///
    /// Behaviour: camera.converted-content.the-camera-does-not-bob-over-converted-lands-bumps
    #[test]
    fn the_camera_does_not_bob_over_converted_lands_bumps() {
        let converted = LandGrid::with_steps(3, LandGrid::DEFAULT.road_width);
        assert!(gentles_the_slope(&converted));
        let (step, swing) = bob(&pitches_running_over_bumps(&converted, 5.0));
        assert!(swing < 1.0 && step < 0.1, "swing {swing}, step {step}");
        let (_, game_swing) = bob(&pitches_running_over_bumps(&LandGrid::DEFAULT, 5.0));
        assert!(game_swing > 3.0, "the game's camera swings {game_swing}");
    }

    /// The pitches over the bumps on the game's own land, every frame's bits folded together, as
    /// the game's camera had them before converted land had a camera of its own.
    const GAMES_PITCHES: u64 = 0x7a48_eab9_e7db_e17f;

    /// On the game's own land the camera follows the slope exactly as the game's does: over the
    /// same bumps its pitch, every frame and to the bit, is what the game's camera's was.
    ///
    /// Behaviour: camera.converted-content.the-games-own-land-follows-the-slope-as-it-always-has
    #[test]
    fn the_games_own_land_follows_the_slope_as_it_always_has() {
        assert!(!gentles_the_slope(&LandGrid::DEFAULT));
        let folded = pitches_running_over_bumps(&LandGrid::DEFAULT, 5.0)
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, p| {
                (h ^ u64::from(p.to_bits())).wrapping_mul(0x0100_0000_01b3)
            });
        assert_eq!(folded, GAMES_PITCHES);
    }

    /// The land an art pack is drawn on is told by the world's grid: the game's grid is the game's
    /// own land, a finer one New Dereth's converted land.
    ///
    /// Behaviour: none (experimental hi-fi art packs)
    #[test]
    fn an_art_pack_sees_converted_land_as_new_dereths_and_the_games_grid_as_its_own() {
        assert_eq!(art_pack_land(&LandGrid::DEFAULT), Land::Game);
        let converted = LandGrid::with_steps(3, LandGrid::DEFAULT.road_width);
        assert_eq!(art_pack_land(&converted), Land::NewDereth);
    }
}
