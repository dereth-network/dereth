//! Where a ray from the picture meets the world, exactly: the card says what is there, and this
//! finds the place on it.

use dereth_primitives::Vec3;
use glam::DVec3;

use crate::land::{Land, BLOCK};
use crate::lens::{landblock, world, Ray};
use crate::look::Cut;
use crate::thing::{Record, What};

/// What is under a point of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub what: What,
    /// The cell the place is in: outdoors the one of its landblock's 64 it lies over, in a
    /// building or dungeon the room.
    pub cell: u32,
    /// The place, in the meters of the cell's landblock ([`crate::world`] makes it one of the
    /// world's).
    pub at: Vec3,
    /// Which way the surface faces there.
    pub normal: Vec3,
}

/// Where `ray` meets `triangles` as `record` stands them, on a side they show, and which way
/// they face there: of all such places the one nearest `seen` meters along it, which is about
/// where the card saw it. What is before that has a hole there, or is cut away.
///
/// The card rounds a triangle's corners to a small part of a point, so one that `ray` passes
/// within `hair` meters of counts too, when no other is where the card saw it.
pub(crate) fn meets(
    ray: &Ray,
    seen: f64,
    hair: f64,
    record: &Record,
    triangles: impl Iterator<Item = [Vec3; 3]>,
) -> Option<(DVec3, glam::Vec3)> {
    let mut best: Option<(f64, f64, DVec3)> = None;
    for t in triangles {
        let [a, b, c] = t.map(|p| record.place(p));
        let (ab, ac) = (b - a, c - a);
        let normal = ab.cross(ac);
        let along = -ray.toward.dot(normal);
        if along <= 0.0 {
            continue;
        }
        let from = ray.from - a;
        let far = from.dot(normal) / along;
        let across = from.cross(ray.toward);
        let (u, v) = (ac.dot(across), -ab.dot(across));
        // How far outside a side the ray passes; each part is that times how long the side
        // looks from there.
        let beside = |part: f64, side: DVec3| -part / side.cross(ray.toward).length();
        let beside = beside(u, ac)
            .max(beside(v, ab))
            .max(beside(along - u - v, c - b));
        if far < 0.0 || beside > hair {
            continue;
        }
        let off = (far - seen).abs() + if beside > 0.0 { 10.0 * hair } else { 0.0 };
        if best.is_none_or(|(least, ..)| off < least) {
            best = Some((off, far, normal));
        }
    }
    best.map(|(_, far, normal)| (ray.at(far), normal.normalize().as_vec3()))
}

impl Land {
    /// Where `ray` first meets the land from above where `cut` leaves it, and which way the
    /// ground faces there.
    pub(crate) fn meets(&self, ray: &Ray, cut: &Cut) -> Option<(DVec3, glam::Vec3)> {
        let side = f64::from(BLOCK) * 255.0;
        let cell = f64::from(self.form.span());
        // The part of the ray over the map.
        let (mut near, mut far) = (0.0_f64, f64::INFINITY);
        for (from, toward) in [(ray.from.x, ray.toward.x), (ray.from.y, ray.toward.y)] {
            if toward.abs() < 1e-12 {
                if !(0.0..side).contains(&from) {
                    return None;
                }
            } else {
                let (a, b) = (-from / toward, (side - from) / toward);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
        }
        // From one side of a square to the next.
        let next = |from: f64, toward: f64, at: f64| {
            if toward.abs() < 1e-12 {
                return f64::INFINITY;
            }
            let c = (from + toward * at) / cell;
            let edge = if toward > 0.0 {
                (c + 1e-9).floor() + 1.0
            } else {
                (c - 1e-9).ceil() - 1.0
            };
            (edge * cell - from) / toward
        };
        while near < far {
            let end = next(ray.from.x, ray.toward.x, near)
                .min(next(ray.from.y, ray.toward.y, near))
                .max(near + 1e-6)
                .min(far);
            let middle = if end.is_finite() {
                (near + end) * 0.5
            } else {
                near
            };
            let (block, at) = landblock(ray.at(middle));
            if self.has(block) {
                let tri = self.triangles_at(block, at.x, at.y);
                let corner = world(u32::from(block) << 16, Vec3::ZERO);
                let mut first: Option<(f64, glam::Vec3)> = None;
                for [a, b, c] in tri {
                    let n = (b - a).cross(c - a).normalize();
                    let along = ray.toward.dot(n.as_dvec3());
                    if along >= 0.0 {
                        continue;
                    }
                    let t = (corner + a.as_dvec3() - ray.from).dot(n.as_dvec3()) / along;
                    let p = ray.at(t);
                    let q = p - corner;
                    let inside = |a: glam::Vec3, b: glam::Vec3| {
                        let (e, d) = ((b - a).as_dvec3(), q - a.as_dvec3());
                        e.x * d.y - e.y * d.x >= -1e-3
                    };
                    if t >= 0.0
                        && inside(a, b)
                        && inside(b, c)
                        && inside(c, a)
                        && cut.has(p)
                        && first.is_none_or(|(f, _)| t < f)
                    {
                        first = Some((t, n));
                    }
                }
                if let Some((t, n)) = first {
                    return Some((ray.at(t), n));
                }
            }
            near = end;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;
    use crate::toy::{turned, HOME};
    use dereth_primitives::num::math;
    use dereth_primitives::Frame;

    const DOWN: DVec3 = DVec3::NEG_Z;

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    /// A square of two meters around its origin, `z` high, that shows upward.
    fn plate(z: f32) -> [[Vec3; 3]; 2] {
        let [a, b, c, d] = [
            v(-1.0, -1.0, z),
            v(1.0, -1.0, z),
            v(1.0, 1.0, z),
            v(-1.0, 1.0, z),
        ];
        [[a, b, c], [a, c, d]]
    }

    fn stood(frame: &Frame, size: f32) -> Record {
        Record::own(0, u32::from(HOME) << 16 | 1, frame, size, 2)
    }

    #[test]
    fn a_ray_meets_a_face_where_it_stands_and_only_from_the_side_it_shows() {
        let record = stood(&turned([50.0, 60.0, 7.0], 45.0), 3.0);
        let corner = world(record.cell, Vec3::ZERO);
        let middle = corner + DVec3::new(50.0, 60.0, 10.0);
        let ray = |off: DVec3, toward: DVec3| Ray {
            from: middle + off - toward * 100.0,
            toward,
        };
        let meets = |ray: &Ray| meets(ray, 100.0, 1e-9, &record, plate(1.0).into_iter());
        // Turned, its corners are to the east and the north, more than four meters away.
        for (x, there) in [(0.0, true), (4.2, true), (4.3, false), (-4.2, true)] {
            let met = meets(&ray(DVec3::X * x, DOWN));
            assert_eq!(met.is_some(), there, "{x}");
            if let Some((at, normal)) = met {
                assert!(at.distance(middle + DVec3::X * x) < 1e-5, "{at}");
                assert!(normal.distance(glam::Vec3::Z) < 1e-6);
            }
        }
        assert_eq!(meets(&ray(DVec3::ZERO, DVec3::Z)), None, "from below");
    }

    #[test]
    fn of_several_faces_it_is_the_one_the_card_saw() {
        let record = stood(&turned([0.0, 0.0, 0.0], 0.0), 1.0);
        let faces = || plate(1.0).into_iter().chain(plate(5.0)).chain(plate(3.0));
        let corner = world(record.cell, Vec3::ZERO);
        let ray = Ray {
            from: corner + DVec3::new(0.2, 0.3, 10.0),
            toward: DOWN,
        };
        for (seen, height) in [(4.8, 5.0), (7.3, 3.0), (100.0, 1.0)] {
            let (at, _) = meets(&ray, seen, 1e-9, &record, faces()).expect("a face");
            assert!((at.z - height).abs() < 1e-9, "{at} seen at {seen}");
        }
    }

    #[test]
    fn a_ray_a_hair_beside_a_face_meets_it() {
        let record = stood(&turned([0.0, 0.0, 0.0], 0.0), 1.0);
        let corner = world(record.cell, Vec3::ZERO);
        // The square reaches a meter to each side; steeply seen, a side is as near as it looks.
        for toward in [DOWN, DVec3::new(1.0, 0.0, -0.1).normalize()] {
            let aside = DVec3::Y.cross(toward).normalize();
            let edge = corner + DVec3::new(1.0, 0.0, 1.0);
            for (off, there) in [(0.009, true), (0.011, false)] {
                let ray = Ray {
                    from: edge - aside * off * aside.x.signum() * -1.0 - toward * 50.0,
                    toward,
                };
                let met = meets(&ray, 50.0, 0.01, &record, plate(1.0).into_iter());
                assert_eq!(met.is_some(), there, "{off} along {toward}");
            }
        }
    }

    #[test]
    fn a_ray_meets_the_land_at_the_first_hill_in_its_way() {
        let (land, ..) = crate::land::tests::hills();
        let corner = world(u32::from(HOME) << 16, Vec3::ZERO);
        // How high `p` is above the land.
        let above = |p: DVec3| {
            let (block, at) = landblock(p);
            p.z - f64::from(land.ground(block, at.x, at.y).0)
        };
        let mut met = 0;
        for i in 0..400 {
            let part = |k: i32, of: i32| f64::from(i * k % of) / f64::from(of);
            let from = corner + DVec3::new(192.0 * part(7, 101), 192.0 * part(13, 103), 150.0);
            let turn = part(29, 107) * std::f64::consts::TAU;
            let down = 0.05 + part(3, 109);
            let (s, c) = math::sin_cos(turn);
            let toward = DVec3::new(c, s, -down).normalize();
            let ray = Ray { from, toward };
            let Some((at, normal)) = land.meets(&ray, &Cut::default()) else {
                continue;
            };
            assert!(above(at).abs() < 1e-3, "{at} is on the ground");
            assert!(normal.as_dvec3().dot(toward) < 0.0);
            let far = at.distance(from);
            let steps = 2_000;
            for step in 1..steps {
                let before = ray.at(far * f64::from(step) / f64::from(steps));
                assert!(
                    above(before) > -1e-3,
                    "{before} is under a hill before {at}"
                );
            }
            met += 1;
        }
        assert!(met > 100, "{met}");
    }

    #[test]
    fn what_is_cut_away_of_the_land_is_looked_through() {
        let (land, ..) = crate::land::tests::hills();
        let middle = world(u32::from(HOME) << 16, v(100.0, 100.0, 500.0));
        let ray = Ray {
            from: middle,
            toward: DOWN,
        };
        let (at, _) = land.meets(&ray, &Cut::default()).expect("a hill");
        assert!(land.meets(&ray, &Cut::heights(0.0, at.z + 0.1)).is_some());
        assert_eq!(land.meets(&ray, &Cut::heights(0.0, at.z - 0.1)), None);
        let level = Ray {
            from: middle,
            toward: DVec3::X,
        };
        assert_eq!(land.meets(&level, &Cut::default()), None);
    }
}
