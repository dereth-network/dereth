//! A camera and the picture it fills: which point of the world is where in the picture, and what
//! a point of the picture looks at.

use dereth_primitives::num::math;
use dereth_primitives::Vec3;
use glam::{DVec2, DVec3, Mat4, Vec4};

use crate::block::cell_at;
use crate::land::BLOCK;
use crate::look::{Camera, Side};

/// Nearer than this, a free camera sees nothing, in meters.
const NEAR: f64 = 0.05;
/// How far a flat camera sees before and behind what it looks at, in meters: across the island.
const DEEP: f64 = 60_000.0;

/// Where something at `at` in the meters of `cell`'s landblock is in the world.
#[must_use]
pub fn world(cell: u32, at: Vec3) -> DVec3 {
    let side = f64::from(BLOCK);
    DVec3::new(
        f64::from(cell >> 24) * side + f64::from(at.x),
        f64::from(cell >> 16 & 0xFF) * side + f64::from(at.y),
        f64::from(at.z),
    )
}

/// The landblock under `at`, and where `at` is in its meters. A place off the map is in the
/// nearest landblock, beyond its edge.
#[must_use]
pub fn landblock(at: DVec3) -> (u16, Vec3) {
    let side = f64::from(BLOCK);
    // LINT-OK: 0 to 254, and meters a landblock's own.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let split = |v: f64| {
        let b = (v / side).floor().clamp(0.0, 254.0);
        (b as u16, (v - b * side) as f32)
    };
    let ((bx, x), (by, y)) = (split(at.x), split(at.y));
    // LINT-OK: a height in meters.
    #[allow(clippy::cast_possible_truncation)]
    let z = at.z as f32;
    (bx << 8 | by, Vec3::new(x, y, z))
}

/// The outdoor cell under `at`, and where `at` is in the meters of its landblock.
#[must_use]
pub fn outdoors(at: DVec3) -> (u32, Vec3) {
    let (block, at) = landblock(at);
    (cell_at(block, at), at)
}

/// A line from a point in a direction one long, in world meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub from: DVec3,
    pub toward: DVec3,
}

impl Ray {
    /// The point `far` meters along it.
    #[must_use]
    pub fn at(&self, far: f64) -> DVec3 {
        self.from + self.toward * far
    }

    /// Where it meets the plane through `on` that faces `normal`, if it does so ahead.
    #[must_use]
    pub fn meets(&self, on: DVec3, normal: DVec3) -> Option<DVec3> {
        let along = self.toward.dot(normal);
        let far = (on - self.from).dot(normal) / along;
        (along.abs() > 1e-9 && far >= 0.0).then(|| self.at(far))
    }
}

/// A camera looking into a picture of some size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// What the picture's middle looks from: the eye, or for a flat camera what it looks at.
    pub(crate) eye: DVec3,
    /// The camera's own directions, each one long.
    pub(crate) right: DVec3,
    pub(crate) up: DVec3,
    pub(crate) ahead: DVec3,
    pub(crate) size: DVec2,
    /// How many points of the picture a meter covers: a meter away for a free camera, anywhere
    /// for a flat one.
    pub(crate) scale: f64,
    pub(crate) flat: bool,
}

impl Lens {
    /// `camera` looking into a picture `size` points wide and high.
    #[must_use]
    pub fn new(camera: &Camera, size: [u32; 2]) -> Self {
        let size = DVec2::new(f64::from(size[0].max(1)), f64::from(size[1].max(1)));
        match *camera {
            Camera::Free {
                eye,
                heading,
                pitch,
                fov,
            } => {
                let (hs, hc) = math::sin_cos(heading.to_radians());
                let (ps, pc) = math::sin_cos(pitch.clamp(-90.0, 90.0).to_radians());
                let right = DVec3::new(hc, -hs, 0.0);
                let ahead = DVec3::new(pc * hs, pc * hc, ps);
                let half = (fov.clamp(1.0, 170.0) * 0.5).to_radians();
                Self {
                    eye,
                    right,
                    up: right.cross(ahead),
                    ahead,
                    size,
                    scale: size.y * 0.5 / math::tan(half),
                    flat: false,
                }
            }
            Camera::Flat {
                side,
                turns,
                center,
                height,
            } => {
                let first = match side {
                    Side::Top | Side::Front => 0,
                    Side::Side => 3,
                };
                let (toward, right) = [
                    (DVec3::Y, DVec3::X),
                    (DVec3::X, DVec3::NEG_Y),
                    (DVec3::NEG_Y, DVec3::NEG_X),
                    (DVec3::NEG_X, DVec3::Y),
                ][(first + usize::from(turns)) % 4];
                let (up, ahead) = match side {
                    Side::Top => (toward, DVec3::NEG_Z),
                    Side::Front | Side::Side => (DVec3::Z, toward),
                };
                Self {
                    eye: center,
                    right,
                    up,
                    ahead,
                    size,
                    scale: size.y / height.max(1e-3),
                    flat: true,
                }
            }
        }
    }

    /// The way to the right of the picture in the world, one long.
    #[must_use]
    pub const fn right(&self) -> DVec3 {
        self.right
    }

    /// The way up the picture.
    #[must_use]
    pub const fn up(&self) -> DVec3 {
        self.up
    }

    /// The way the picture's middle looks.
    #[must_use]
    pub const fn ahead(&self) -> DVec3 {
        self.ahead
    }

    /// Where `at` is in the picture, in points from its upper left corner, which may be outside
    /// it; nothing when it is behind a free camera.
    #[must_use]
    pub fn project(&self, at: DVec3) -> Option<DVec2> {
        let v = at - self.eye;
        let deep = v.dot(self.ahead);
        if !self.flat && deep < NEAR {
            return None;
        }
        let far = if self.flat { 1.0 } else { deep };
        let seen = DVec2::new(v.dot(self.right), -v.dot(self.up)) * (self.scale / far);
        Some(self.size * 0.5 + seen)
    }

    /// What the point `at` of the picture, from its upper left corner, looks along. A flat
    /// camera's rays start before everything there is.
    #[must_use]
    pub fn ray(&self, at: DVec2) -> Ray {
        let v = (at - self.size * 0.5) / self.scale;
        let aside = self.right * v.x - self.up * v.y;
        if self.flat {
            Ray {
                from: self.eye + aside - self.ahead * DEEP,
                toward: self.ahead,
            }
        } else {
            Ray {
                from: self.eye,
                toward: (self.ahead + aside).normalize(),
            }
        }
    }

    /// How many points of the picture a meter at `at` covers.
    #[must_use]
    pub fn points_a_meter(&self, at: DVec3) -> f64 {
        if self.flat {
            self.scale
        } else {
            self.scale / at.distance(self.eye).max(NEAR)
        }
    }

    /// The place whose depth in the picture is `depth`, at the point `at`.
    pub(crate) fn place(&self, at: DVec2, depth: f32) -> DVec3 {
        let depth = f64::from(depth);
        let ray = self.ray(at);
        if self.flat {
            ray.at((1.0 - depth) * 2.0 * DEEP)
        } else {
            let deep = NEAR / depth.max(1e-12);
            ray.at(deep / ray.toward.dot(self.ahead))
        }
    }

    /// From meters around the eye to the card's picture, the nearest at depth 1 and the farthest
    /// at 0.
    pub(crate) fn clip(&self) -> Mat4 {
        let [r, u, a] = [self.right, self.up, self.ahead].map(|v| v.as_vec3());
        let wide = (self.scale * 2.0 / self.size).as_vec2();
        // LINT-OK: small lengths.
        #[allow(clippy::cast_possible_truncation)]
        let (deep, near) = (DEEP as f32, NEAR as f32);
        let rows = if self.flat {
            [
                (r * wide.x).extend(0.0),
                (u * wide.y).extend(0.0),
                (a / (-2.0 * deep)).extend(0.5),
                Vec4::W,
            ]
        } else {
            [
                (r * wide.x).extend(0.0),
                (u * wide.y).extend(0.0),
                Vec4::new(0.0, 0.0, 0.0, near),
                a.extend(0.0),
            ]
        };
        Mat4::from_cols(rows[0], rows[1], rows[2], rows[3]).transpose()
    }

    /// The planes that bound what the picture shows, each a direction and a distance: a point
    /// around the eye is inside where the two add up to something positive.
    pub(crate) fn planes(&self) -> [Vec4; 4] {
        let half = (self.size * 0.5 / self.scale).as_vec2();
        let [r, u, a] = [self.right, self.up, self.ahead].map(|v| v.as_vec3());
        if self.flat {
            [
                r.extend(half.x),
                (-r).extend(half.x),
                u.extend(half.y),
                (-u).extend(half.y),
            ]
        } else {
            [
                (r + a * half.x).normalize().extend(0.0),
                (-r + a * half.x).normalize().extend(0.0),
                (u + a * half.y).normalize().extend(0.0),
                (-u + a * half.y).normalize().extend(0.0),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;

    const EYE: DVec3 = DVec3::new(32_000.0, 34_000.0, 100.0);

    fn lenses() -> Vec<Lens> {
        let free = |heading, pitch| Camera::Free {
            eye: EYE,
            heading,
            pitch,
            fov: 55.0,
        };
        let flat = |side| Camera::Flat {
            side,
            turns: 1,
            center: EYE,
            height: 400.0,
        };
        [
            free(0.0, 0.0),
            free(77.0, -30.0),
            free(200.0, 60.0),
            flat(Side::Top),
            flat(Side::Front),
            flat(Side::Side),
        ]
        .map(|c| Lens::new(&c, [640, 480]))
        .to_vec()
    }

    /// Places all around the eye.
    fn places() -> impl Iterator<Item = DVec3> {
        (0..500).map(|i| {
            let part = |k: i32| f64::from(i * k % 41) - 20.0;
            EYE + DVec3::new(part(3), part(7), part(11)) * 13.0
        })
    }

    #[test]
    fn the_card_puts_a_place_where_the_processor_does() {
        for lens in lenses() {
            let mut seen = 0;
            for place in places() {
                let v = (place - lens.eye).as_vec3();
                let clip = lens.clip() * v.extend(1.0);
                let Some(at) = lens.project(place) else {
                    assert!(clip.w < 0.06, "{place} is behind the eye");
                    continue;
                };
                let (x, y) = (f64::from(clip.x / clip.w), f64::from(clip.y / clip.w));
                let point = DVec2::new(x + 1.0, 1.0 - y) * 0.5 * lens.size;
                let off = point.distance(at) / at.length().max(1.0);
                assert!(off < 1e-3, "{place}: {point} is not {at}");
                // And its depth leads back to it.
                let depth = clip.z / clip.w;
                assert!((0.0..=1.0).contains(&depth));
                let back = lens.place(at, depth);
                assert!(back.distance(place) < 0.1, "{place}: {back}");
                seen += 1;
            }
            assert!(seen > 100, "{seen}");
        }
    }

    #[test]
    fn what_is_nearer_is_deeper_in_the_card_s_picture() {
        for lens in lenses() {
            let depth = |far: f64| {
                let clip = lens.clip() * (lens.ahead * far).as_vec3().extend(1.0);
                clip.z / clip.w
            };
            assert!(depth(1.0) > depth(20.0) && depth(20.0) > depth(5_000.0));
        }
    }

    #[test]
    fn the_planes_hold_just_what_the_picture_shows() {
        for lens in lenses() {
            for place in places() {
                let v = (place - lens.eye).as_vec3().extend(1.0);
                let inside = lens.planes().iter().all(|p| p.dot(v) >= 0.0);
                let shown = lens
                    .project(place)
                    .is_some_and(|at| at.cmpge(DVec2::ZERO).all() && at.cmple(lens.size).all());
                assert_eq!(inside, shown, "{place}");
            }
        }
    }
}
