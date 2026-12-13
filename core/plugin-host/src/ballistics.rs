//! A projectile's arc: launched at a speed, falling under gravity, to pass through a point.
//!
//! Plain kinematics. A body launched at speed `v` and elevation `θ` is, `t` seconds later,
//! `v cos θ · t` along the ground and `v sin θ · t − g t² / 2` up. Through a point `d` metres away
//! along the ground and `h` metres up, the elevation's tangent is a root of
//! `g d² tan²θ / 2v² − d tanθ + (h + g d² / 2v²) = 0`:
//! `tan θ = (v² ∓ √(v⁴ − g (g d² + 2 h v²))) / g d`, the lower root the flat arc and the upper one
//! the lob. With nothing under the root, that speed cannot reach the point.

use dereth_primitives::num::math;

/// Gravity's pull, metres a second squared: the world's own.
#[allow(clippy::cast_lossless)] // LINT-OK: an f32 widened, in a const
pub const G: f64 = -(dereth_primitives::num::consts::GRAVITY as f64);

/// One arc from the launch to the target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    /// The launch's elevation above level, radians.
    pub angle: f64,
    /// The speed along the ground, metres a second.
    pub along: f64,
    /// The speed upward at the launch, metres a second.
    pub up: f64,
    /// The seconds from the launch to the target.
    pub seconds: f64,
    /// The arc's highest point above the launch, metres; 0 when it never rises.
    pub apex: f64,
}

impl Arc {
    /// Where the projectile is `t` seconds after the launch: metres along the ground, and up.
    #[must_use]
    pub fn at(&self, t: f64) -> (f64, f64) {
        (self.along * t, self.up * t - G * t * t / 2.0)
    }
}

/// The arc at `speed` (metres a second) through a point `d` metres away along the ground and `h`
/// metres up from the launch: the flat one, or the lob when `high`. `None` when the speed cannot
/// reach it, or the point is the launch itself.
#[must_use]
pub fn arc(d: f64, h: f64, speed: f64, high: bool) -> Option<Arc> {
    if speed <= 0.0 || !d.is_finite() || !h.is_finite() || d < 0.0 {
        return None;
    }
    let v2 = speed * speed;
    let (angle, along, up) = if d < 1e-9 {
        // Straight up or straight down.
        if h > 0.0 {
            if v2 < 2.0 * G * h {
                return None;
            }
            (std::f64::consts::FRAC_PI_2, 0.0, speed)
        } else if h < 0.0 {
            (-std::f64::consts::FRAC_PI_2, 0.0, -speed)
        } else {
            return None;
        }
    } else {
        let disc = v2 * v2 - G * (G * d * d + 2.0 * h * v2);
        if disc < 0.0 {
            return None;
        }
        let root = disc.sqrt();
        let tan = if high { v2 + root } else { v2 - root } / (G * d);
        let cos = 1.0 / (1.0 + tan * tan).sqrt();
        (math::atan(tan), speed * cos, speed * cos * tan)
    };
    let seconds = if along > 0.0 {
        d / along
    } else {
        // Up or down a column: the time to rise (or fall) `h`, the earlier root.
        let disc = up * up - 2.0 * G * h;
        (up - disc.max(0.0).sqrt()) / G
    };
    let apex = if up > 0.0 { up * up / (2.0 * G) } else { 0.0 };
    Some(Arc {
        angle,
        along,
        up,
        seconds,
        apex,
    })
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the arc's kinematics; what a plugin reads of it is pinned by the `nav/shot`
    //! conformance case).
    use super::{arc, G};
    use dereth_primitives::num::math;

    /// Each arc is checked against the closed forms, not against itself: on level ground the
    /// range at elevation θ is `v² sin 2θ / g`, the highest point `v² sin² θ / 2g` and the time
    /// `2 v sin θ / g`; the farthest level range is `v² / g`, at 45°.
    #[test]
    fn an_arc_on_level_ground_meets_the_range_height_and_time_of_the_closed_forms() {
        for (v, d) in [(25.0, 10.0), (25.0, 40.0), (40.0, 60.0), (20.0, 5.0)] {
            for high in [false, true] {
                let a = arc(d, 0.0, v, high).expect("in range");
                let theta = a.angle;
                let range = v * v * math::sin(2.0 * theta) / G;
                assert!((range - d).abs() < 1e-6, "v {v} d {d}: range {range}");
                let apex = v * v * math::sin(theta).powi(2) / (2.0 * G);
                assert!((a.apex - apex).abs() < 1e-6, "apex {} {apex}", a.apex);
                let time = 2.0 * v * math::sin(theta) / G;
                assert!((a.seconds - time).abs() < 1e-6, "time {} {time}", a.seconds);
                // The flat arc rises at most 45°, the lob at least; they are the two elevations
                // of one range, about 45°.
                let quarter_turn_half = std::f64::consts::FRAC_PI_4;
                assert!(if high {
                    theta >= quarter_turn_half
                } else {
                    theta <= quarter_turn_half
                });
                let other = arc(d, 0.0, v, !high).expect("in range").angle;
                let quarter = std::f64::consts::FRAC_PI_2;
                assert!((theta + other - quarter).abs() < 1e-9);
            }
        }
        let v = 25.0_f64;
        let farthest = v * v / G;
        let at = arc(farthest, 0.0, v, false).expect("the farthest range");
        assert!((at.angle - std::f64::consts::FRAC_PI_4).abs() < 1e-6);
        assert!(arc(farthest + 0.01, 0.0, v, false).is_none());
    }

    /// Up and down: the arc passes through the point it aims at, its time is the time to cover
    /// the ground at its level speed, and the speed it is launched at is the speed asked.
    #[test]
    fn an_arc_to_a_point_above_or_below_passes_through_it_at_the_speed_asked() {
        for (d, h) in [(30.0, 2.0), (30.0, -5.0), (12.0, 8.0), (50.0, -20.0)] {
            for high in [false, true] {
                let a = arc(d, h, 30.0, high).expect("in range");
                let (x, z) = a.at(a.seconds);
                assert!(
                    (x - d).abs() < 1e-6 && (z - h).abs() < 1e-6,
                    "{d} {h}: {x} {z}"
                );
                assert!((math::hypot(a.along, a.up) - 30.0).abs() < 1e-9);
                assert!((math::tan(a.angle) - a.up / a.along).abs() < 1e-9);
            }
        }
        // The highest point it can reach straight above is v² / 2g.
        let v = 14.0_f64;
        let top = v * v / (2.0 * G);
        assert!(arc(0.0, top - 0.01, v, false).is_some());
        assert!(arc(0.0, top + 0.01, v, false).is_none());
        // Uphill at a distance a speed reaches on the level, it may not.
        assert!(arc(60.0, 0.0, 25.0, false).is_some());
        assert!(arc(60.0, 6.0, 25.0, false).is_none());
    }
}
