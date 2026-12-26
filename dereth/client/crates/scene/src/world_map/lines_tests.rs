//! Behaviour: none (this client's own world map, not a behaviour of the retail client)

use super::*;

/// The roads of the vertices `at`, and nothing else.
fn roads_of(at: &[(usize, usize)]) -> Vec<Shape> {
    let mut road = vec![false; VERTS * VERTS];
    for &(x, y) in at {
        road[y * VERTS + x] = true;
    }
    roads(&road)
}

/// The stretches among `shapes`, and whether they are a yard's.
fn stretches(shapes: &[Shape]) -> Vec<([f32; 2], [f32; 2], bool)> {
    shapes
        .iter()
        .filter_map(|s| match *s {
            Shape::Road { from, to, yard } => Some((from, to, yard)),
            _ => None,
        })
        .collect()
}

/// A road is joined to the vertices beside it, and across a corner only where no vertex beside
/// both joins them, so a step in it is not cut across as well.
#[test]
fn a_road_is_joined_across_a_corner_only_where_nothing_else_joins_it() {
    // East, then up a step, then across a corner to the north-east and one to the north-west.
    let shapes = roads_of(&[(100, 100), (101, 100), (101, 101), (102, 102), (101, 103)]);
    assert_eq!(stretches(&shapes).len(), 4, "{shapes:?}");
    // A square of four is its four sides, and paved.
    let square = roads_of(&[(100, 100), (101, 100), (100, 101), (101, 101)]);
    assert_eq!(stretches(&square).len(), 4, "{square:?}");
    assert!(
        square.contains(&Shape::Paved {
            at: [100.0, 100.0],
            yard: true
        }),
        "{square:?}"
    );
    assert!(
        roads_of(&[(100, 100)]).is_empty(),
        "one vertex alone is no road"
    );
}

/// Easing a road takes the corners off its steps and keeps its ends where they are, every point
/// within the width of a landcell of its vertex.
#[test]
fn a_road_in_steps_is_eased_and_keeps_its_ends() {
    let steps: Vec<(usize, usize)> = (0..30).map(|i| (100 + i, 100 + i / 3)).collect();
    let eased = stretches(&roads_of(&steps));
    let turn = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        (u[0] * v[1] - u[1] * v[0]).abs()
    };
    let mut points: Vec<[f32; 2]> = eased.iter().map(|s| s.0).collect();
    points.push(eased[eased.len() - 1].1);
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let most = (points.windows(3).map(|p| turn(p[0], p[1], p[2]))).fold(0.0, f32::max);
    // Along the vertices themselves the road turns by a whole landcell at each step.
    assert!(most < 0.4, "{most}");
    assert!(points.contains(&[100.0, 100.0]) && points.contains(&[129.0, 109.0]));
    for (point, &(x, y)) in points.iter().zip(&steps) {
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a vertex.
        let off = [point[0] - x as f32, point[1] - y as f32];
        assert!(off[0].abs() <= EASED && off[1].abs() <= EASED, "{off:?}");
    }
}

/// A few road vertices joined are a yard; as many as make a road are not.
#[test]
fn a_small_patch_of_road_is_a_yard() {
    let row = |n: usize| -> Vec<(usize, usize)> { (0..n).map(|i| (100 + i, 100)).collect() };
    assert!(stretches(&roads_of(&row(YARD - 1))).iter().all(|s| s.2));
    assert!(stretches(&roads_of(&row(YARD))).iter().all(|s| !s.2));
}

/// Every landcell a shape touches, and those about it a wide road reaches, know it; those further
/// off do not.
#[test]
fn a_shape_is_found_from_the_landcells_it_touches() {
    let house = Footprint {
        middle: [500.0, 600.0],
        east: [
            std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2,
        ],
        half: [3.0, 1.0],
        over_water: false,
    };
    let lines = Lines::new(&vec![false; VERTS * VERTS], &[house]);
    for near in [(500, 600), (502, 602), (497, 597), (504, 600)] {
        assert_eq!(lines.near(near), [0], "{near:?}");
    }
    for far in [(510, 600), (500, 610), (490, 590), (0, 0)] {
        assert!(lines.near(far).is_empty(), "{far:?}");
    }
    assert_eq!(lines.shapes(), [Shape::Building(house)]);
    // Two landcells along its own east.
    let (along, across) = house.along((500.0 + 2.0f32.sqrt(), 600.0 + 2.0f32.sqrt()));
    assert!(
        (along - 2.0).abs() < 1e-4 && across.abs() < 1e-4,
        "{along} {across}"
    );
}
