//! AC2's statics that stand on its ground (a table, a barrel, a crate, a tent on its stone base),
//! each set down on the converted ground where it stood on AC2's.
//!
//! **Why:** the converted ground on 8 m squares cannot follow AC2's 10 m ground everywhere, even
//! pinned to it ([`crate::ac2_world::pinned`]): where AC2 levels a spot on a hillside (a camp's
//! floor), the converted ground under it can still lean. A static moved by as much as the ground
//! differs under its origin, or with the statics beside it ([`crate::ac2_world::joined`]), then
//! stands with its feet off the converted ground on the side where it falls away, and floats. So
//! the ground under these statics is pinned to AC2's harder than elsewhere
//! ([`crate::ac2_world::pinned::weights`]), and each is set down on its own feet.
//!
//! **Which:** a static no wider than [`WIDEST`] either way, not a building's shell (a building
//! with rooms of its own keeps its floors' rule), that sits on AC2's ground ([`sits`]): its lowest
//! point lies within [`DEEPEST`] under AC2's ground or [`HIGHEST`] over it, or its bottom does, the
//! highest-standing of its points within [`BOTTOM`] of its lowest in height. A tent's stone base
//! set into a slope behind and on the ground in front sits by its bottom. One AC2 sets deeper (a
//! rock half sunk, a post) stands by its buried points as before ([`crate::ac2_world::buried`]);
//! one standing higher stands on something else (a jug on a table), and moves with the statics
//! beside it: with those set into the ground when any is, else with the nearest that stands on it.
//!
//! **How far it moves:** its feet are its points within [`CONTACT`] of its lowest, or of AC2's
//! ground where it stands into it. It moves down until none of its feet stands higher over the
//! converted ground than over AC2's (a foot AC2 sets into its ground at most up to the converted
//! ground): the least, over its feet, of the converted ground less AC2's plus how deep AC2 sets the
//! foot. Where the pinned ground matches AC2's, that is as far as the ground moved; where pinning
//! could not reach (a corner held up a cliff beside a tent), it is set down until its lowest foot
//! touches. A dip under one foot sinks the rest, so it sinks no more than [`SINK`] below where the
//! ground under its origin, or its buried points, would stand it.

use crate::ac2_world::buried::Point;

/// The widest a static standing on the ground can be, east to west or south to north, meters:
/// as wide as a static joins others ([`crate::ac2_world::joined::WIDEST`]); the land's own shapes
/// AC2 places as statics (a cliff, a whole mountainside) are wider.
pub const WIDEST: f64 = crate::ac2_world::joined::WIDEST;
/// A point within this of a static's lowest in height is of its bottom, meters.
pub const BOTTOM: f64 = 0.1;
/// How deep under AC2's ground the lowest point of a static standing on it can lie, meters.
pub const DEEPEST: f64 = 0.6;
/// How high over AC2's ground the lowest point of a static standing on it can lie, meters.
pub const HIGHEST: f64 = 0.15;
/// A point within this of a static's lowest (or of AC2's ground) is one of its feet, meters.
pub const CONTACT: f64 = 0.05;
/// The most a static is sunk below where its own ground would stand it, meters.
pub const SINK: f64 = 2.0;

/// How far `p` stands over AC2's ground (negative: under it).
#[must_use]
pub fn over(p: &Point) -> f64 {
    p.z - p.ac2
}

/// Whether a static whose lowest point stands `lowest` over AC2's ground (negative: under it)
/// stands on that ground.
#[must_use]
pub fn rests(lowest: f64) -> bool {
    (-DEEPEST..=HIGHEST).contains(&lowest)
}

/// How far the lowest of `points` stands over AC2's ground (negative: under it) when a static of
/// those points `width` wide sits on AC2's ground: its lowest point or its bottom within the
/// margins ([`rests`]); `None` when it does not.
#[must_use]
pub fn sits(points: &[Point], width: f64) -> Option<f64> {
    if width > WIDEST {
        return None;
    }
    let lowest = points.iter().map(over).min_by(f64::total_cmp)?;
    let floor = points.iter().map(|p| p.z).min_by(f64::total_cmp)?;
    let bottom = points
        .iter()
        .filter(|p| p.z <= floor + BOTTOM)
        .map(over)
        .max_by(f64::total_cmp)?;
    (rests(lowest) || rests(bottom)).then_some(lowest)
}

/// Whether point `p` is a foot of a static whose lowest point stands `lowest` over AC2's ground.
#[must_use]
pub fn is_foot(p: &Point, lowest: f64) -> bool {
    over(p) <= lowest.max(0.0) + CONTACT
}

/// How far a static standing on AC2's ground moves from its AC2 height (AC2 meters to the
/// converted world's), by its `feet`, given how far its own ground would move it (`own`); `None`
/// with no feet.
#[must_use]
pub fn shift(feet: &[Point], own: f64) -> Option<f64> {
    let least = feet
        .iter()
        .map(|p| p.converted - p.ac2 + (-over(p)).max(0.0))
        .min_by(f64::total_cmp)?;
    Some(least.max(own - SINK))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the AC2 world's statics standing on its ground)
    use super::*;

    fn point(z: f64, ac2: f64, converted: f64) -> Point {
        Point {
            z,
            ac2,
            converted,
            wet: false,
        }
    }

    /// A camp beside a cliff, as measured: AC2 levels it at 165.5 m, and the converted ground
    /// under a bench there leans 0.6 m over 2.8 m, from 94.715 m to 95.314 m; its origin's
    /// ground and its neighbors' stood it at -70.19 m, one end 0.6 m over the converted ground.
    #[test]
    fn a_bench_on_ground_that_leans_where_ac2s_was_level_stands_on_its_lowest_foot() {
        let feet = [
            point(165.5, 165.5, 94.715),
            point(165.5, 165.5, 94.9),
            point(165.5, 165.5, 95.314),
        ];
        let s = shift(&feet, -70.19).expect("it has feet");
        assert!((s - (94.715 - 165.5)).abs() < 1e-9, "{s}");
        // No foot stands over the converted ground; before, one stood 0.6 m over it.
        for f in &feet {
            assert!(f.z + s - f.converted <= 1e-9);
        }
        assert!(feet[0].z - 70.19 - feet[0].converted > 0.59);
    }

    #[test]
    fn a_foot_ac2_sets_into_its_ground_may_rise_to_the_converted_ground_but_not_over_it() {
        // On a slope both grounds share: the uphill foot 0.2 m in, the downhill one on it. It
        // moves by exactly what the ground moves.
        let d = -70.0;
        let feet = [
            point(100.0, 100.2, 100.2 + d),
            point(100.0, 100.0, 100.0 + d),
        ];
        assert!((shift(&feet, d).unwrap() - d).abs() < 1e-9);
        // Where the converted ground under the uphill foot sags 0.15 m, the foot still stays in.
        let sag = [
            point(100.0, 100.2, 100.05 + d),
            point(100.0, 100.0, 100.0 + d),
        ];
        assert!((shift(&sag, d).unwrap() - d).abs() < 1e-9);
        // A static AC2 stands a little over its ground keeps its gap.
        let gap = [point(100.1, 100.0, 100.0 + d)];
        assert!((shift(&gap, d).unwrap() - d).abs() < 1e-9);
    }

    #[test]
    fn a_dip_under_one_foot_sinks_the_rest_no_deeper_than_the_cap() {
        let feet = [point(100.0, 100.0, 27.0), point(100.0, 100.0, 30.0)];
        // Its own ground would stand it at -70: the dip asks -73, the cap holds it at -72.
        assert_eq!(shift(&feet, -70.0), Some(-70.0 - SINK));
        assert_eq!(shift(&[], -70.0), None);
    }

    /// The tent at that camp: a dome on a stone base 11 m across whose flat bottom stands on
    /// AC2's ground in front and 0.8 m into the slope behind. It sits by its bottom; a post set a
    /// meter deep, a jug on a table and a cliff wider than any static that sits do not.
    #[test]
    fn a_wide_static_sits_on_the_ground_by_its_bottom() {
        let tent = [
            point(165.5, 165.5, 0.0),
            point(165.5, 166.3, 0.0),
            point(165.55, 165.5, 0.0),
            point(171.0, 165.5, 0.0),
        ];
        let lowest = sits(&tent, 11.0).expect("it sits");
        assert!((lowest + 0.8).abs() < 1e-9, "{lowest}");
        assert_eq!(sits(&tent, WIDEST + 1.0), None);
        let post = [point(99.0, 100.0, 0.0), point(102.0, 100.0, 0.0)];
        assert_eq!(sits(&post, 0.3), None);
        let jug = [point(100.9, 100.0, 0.0), point(101.2, 100.0, 0.0)];
        assert_eq!(sits(&jug, 0.3), None);
        assert_eq!(sits(&[], 1.0), None);
    }

    #[test]
    fn a_static_stands_on_the_ground_only_with_its_lowest_point_near_it() {
        assert!(rests(0.0));
        assert!(rests(-0.54), "a barrel's lowest point");
        assert!(rests(HIGHEST));
        assert!(!rests(-1.0), "a post set deep");
        assert!(!rests(0.9), "a jug on a table");
        // Its feet: within the contact of its lowest, or of the ground where it stands into it.
        let on = point(100.0, 100.0, 0.0);
        let leg_top = point(100.3, 100.0, 0.0);
        let sunk = point(99.5, 100.0, 0.0);
        assert!(is_foot(&on, -0.5) && is_foot(&sunk, -0.5) && !is_foot(&leg_top, -0.5));
        let hovering = point(100.1, 100.0, 0.0);
        assert!(is_foot(&hovering, 0.1) && !is_foot(&leg_top, 0.1));
    }
}
