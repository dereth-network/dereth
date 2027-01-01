//! What the pointer finds: the thing that is seen there, the place on it, and which way it faces.

use dereth_primitives::Vec3;
use glam::DVec3;
use lyceum_stage::{world, Camera, Edge, Hit, Look, Side, Thing, What};

use crate::bench::Bench;
use crate::toy::{at, turned, Toy, BOX, BOX_AT, EAST, HOME, HOUSE_AT, LEVEL, PANE, TOWER_AT};

const OBJECT: What = What::Object {
    block: HOME,
    index: 0,
};
const TOWER: What = What::Object {
    block: HOME,
    index: 1,
};

/// The place `(x, y, z)` of the home landblock in the world.
fn home(x: f32, y: f32, z: f32) -> DVec3 {
    world(u32::from(HOME) << 16, Vec3::new(x, y, z))
}

fn from(side: Side, center: DVec3, height: f64) -> Look {
    let camera = Camera::Flat {
        side,
        turns: 0,
        center,
        height,
    };
    Look {
        camera,
        ..Look::default()
    }
}

fn eye(eye: DVec3, heading: f64, pitch: f64) -> Look {
    let camera = Camera::Free {
        eye,
        heading,
        pitch,
        fov: 60.0,
    };
    Look {
        camera,
        ..Look::default()
    }
}

/// `hit` is on `what` at `place`, where it faces `normal`.
fn on(hit: Option<Hit>, what: What, place: DVec3, normal: [f32; 3]) {
    let hit = hit.unwrap_or_else(|| panic!("nothing, not {what:?}"));
    assert_eq!(hit.what, what);
    let there = world(hit.cell, hit.at);
    // A point of the picture is a few centimeters wide.
    assert!(there.distance(place) < 0.12, "{there} is not {place}");
    let [x, y, z] = normal;
    let off = [hit.normal.x - x, hit.normal.y - y, hit.normal.z - z];
    assert!(off.iter().all(|o| o.abs() < 0.02), "{:?}", hit.normal);
}

const UP: [f32; 3] = [0.0, 0.0, 1.0];
const SOUTH: [f32; 3] = [0.0, -1.0, 0.0];

#[test]
fn from_above_it_finds_tops_and_the_ground_beside_them() {
    let mut bench = Bench::of(Toy::village().shared());
    bench.settle(&from(Side::Top, home(45.0, 45.0, 0.0), 25.0));
    let [x, y, z] = BOX_AT;
    let top = home(x + 0.5, y - 0.5, z + 2.0);
    on(bench.found(top), OBJECT, top, UP);
    let [x, y, z] = TOWER_AT;
    // The upper box, and the lower one's edge around it.
    let top = home(x + 0.2, y + 0.2, z + 3.0);
    on(bench.found(top), TOWER, top, UP);
    let edge = home(x + 0.8, y + 0.8, z + 2.0);
    on(bench.found(edge), TOWER, edge, UP);
    let ground = home(45.0, 50.0, LEVEL);
    let hit = bench.found(ground);
    on(hit, What::Ground { block: HOME }, ground, UP);
    // The second cell to the east, the third to the north.
    assert_eq!(hit.map(|h| h.cell & 0xFFFF), Some(8 + 2 + 1));
}

#[test]
fn from_a_side_it_finds_walls() {
    let mut bench = Bench::of(Toy::village().shared());
    let [x, y, z] = BOX_AT;
    let wall = home(x + 0.3, y - 1.0, z + 1.2);
    let mut front = from(Side::Front, wall, 12.0);
    front.cut.low.y = wall.y - 5.0;
    bench.settle(&front);
    on(bench.found(wall), OBJECT, wall, SOUTH);
    // As an eye sees it, ten meters away.
    bench.settle(&eye(wall - DVec3::Y * 10.0, 0.0, 0.0));
    on(bench.found(wall), OBJECT, wall, SOUTH);
    // Higher and to one side.
    bench.settle(&eye(home(x - 6.0, y - 8.0, z + 6.0), 37.0, -30.0));
    on(bench.found(wall), OBJECT, wall, SOUTH);
    let top = home(x, y, z + 2.0);
    on(bench.found(top), OBJECT, top, UP);
    // Hills rise to the east on the next landblock, two meters a cell.
    let slope = home(192.0 + 36.0, y, LEVEL + 3.0);
    bench.settle(&eye(slope + DVec3::new(-20.0, 0.0, 12.0), 90.0, -31.0));
    let hit = bench.found(slope).expect("a hill");
    assert_eq!(hit.what, What::Ground { block: EAST });
    assert!(hit.normal.x < -0.05 && hit.normal.z > 0.9, "{hit:?}");
}

#[test]
fn a_thing_is_found_as_large_and_as_turned_as_it_stands() {
    let mut bench = Bench::of(Toy::village().shared());
    let thing = Thing {
        cell: u32::from(HOME) << 16 | 1,
        frame: turned([20.0, 20.0, LEVEL], 45.0),
        size: 4.0,
        model: Some(BOX),
        ..Thing::default()
    };
    bench.set(77, Some(thing));
    bench.settle(&from(Side::Top, home(20.0, 20.0, 0.0), 25.0));
    // Eight meters high, its corners to the four winds.
    for (x, y) in [(20.0, 20.0), (25.3, 20.0), (20.0, 14.7), (23.0, 17.5)] {
        let top = home(x, y, LEVEL + 8.0);
        on(bench.found(top), What::Thing(77), top, UP);
    }
    for (x, y) in [(23.6, 23.6), (16.4, 23.6), (26.0, 20.0)] {
        let ground = home(x, y, LEVEL);
        on(
            bench.found(ground),
            What::Ground { block: HOME },
            ground,
            UP,
        );
    }
}

#[test]
fn holes_and_what_is_held_are_looked_through() {
    let mut bench = Bench::of(Toy::village().shared());
    let pane = Thing {
        cell: u32::from(HOME) << 16 | 1,
        frame: at([20.0, 60.0, LEVEL]),
        model: Some(PANE),
        ..Thing::default()
    };
    bench.set(1, Some(pane));
    let behind = Thing {
        frame: at([19.0, 64.0, LEVEL]),
        model: Some(BOX),
        ..pane
    };
    bench.set(2, Some(behind));
    let mut front = from(Side::Front, home(20.0, 60.0, LEVEL + 2.0), 10.0);
    front.cut.low.y = home(0.0, 50.0, 0.0).y;
    bench.settle(&front);
    // Its west half is a hole, with the box behind it.
    let solid = home(21.0, 60.0, LEVEL + 1.0);
    on(bench.found(solid), What::Thing(1), solid, SOUTH);
    let through = home(19.0, 63.0, LEVEL + 1.0);
    on(bench.found(through), What::Thing(2), through, SOUTH);

    // Held, it is drawn all the same, its hole too, and what is behind it is found.
    let colors = [solid, through].map(|at| bench.color(at));
    bench.set(1, Some(Thing { held: true, ..pane }));
    bench.settle(&front);
    assert_eq!([solid, through].map(|at| bench.color(at)), colors);
    assert_ne!(bench.found(solid).map(|h| h.what), Some(What::Thing(1)));
}

#[test]
fn a_marker_stands_for_a_thing_without_a_model() {
    let mut bench = Bench::of(Toy::village().shared());
    let place = Vec3::new(20.0, 20.0, LEVEL + 1.0);
    let thing = Thing {
        cell: u32::from(HOME) << 16 | 1,
        frame: at([place.x, place.y, place.z]),
        ..Thing::default()
    };
    bench.set(5, Some(thing));
    bench.settle(&from(Side::Top, home(20.0, 20.0, 0.0), 100.0));
    let there = world(thing.cell, place);
    on(bench.found(there), What::Thing(5), there, UP);

    // Pressed a little beside it, it is meant all the same.
    let [x, y] = bench.point(there);
    let beside = |by: u32| {
        let near = [[x - by, y], [x + by, y], [x, y - by], [x, y + by]];
        near.map(|at| (bench.pick(at).map(|h| h.what), bench.pick_near(at, 8)))
    };
    let (one, ground) = (Some(What::Thing(5)), Some(What::Ground { block: HOME }));
    assert_eq!(beside(0), [(one, one); 4]);
    assert_eq!(beside(12), [(ground, one); 4]);
    assert_eq!(beside(24), [(ground, None); 4]);
}

#[test]
fn a_box_finds_what_shows_in_it_and_nothing_else() {
    let mut bench = Bench::of(Toy::village().shared());
    let thing = |i: u16| Thing {
        cell: u32::from(HOME) << 16 | 1,
        frame: at([
            10.0 + f32::from(i % 5) * 6.0,
            10.0 + f32::from(i / 5) * 6.0,
            LEVEL,
        ]),
        model: Some(BOX),
        hidden: i == 12,
        // Not new, which would make markers of them.
        before: Edge::Same,
        ..Thing::default()
    };
    bench.fill((0..25).map(|i| (i.into(), thing(i))));
    bench.settle(&from(Side::Top, home(22.0, 22.0, 0.0), 40.0));
    // Around the three by three in the middle, one of which is hidden.
    let corners = [home(14.0, 14.0, 0.0), home(30.0, 30.0, 0.0)].map(|p| bench.point(p));
    let nine = [6, 7, 8, 11, 13, 16, 17, 18].map(What::Thing);
    assert_eq!(bench.pick_box(corners[0], corners[1]), nine);
    assert_eq!(bench.pick_box(corners[1], corners[0]), nine, "either way");
    // One that is beneath another shows nowhere.
    let above = Thing {
        frame: at([16.0, 16.0, LEVEL + 5.0]),
        size: 2.0,
        ..thing(0)
    };
    bench.set(99, Some(above));
    bench.settle(&from(Side::Top, home(22.0, 22.0, 0.0), 40.0));
    let found = bench.pick_box(corners[0], corners[1]);
    assert!(found.contains(&What::Thing(99)) && !found.contains(&What::Thing(6)));
}

#[test]
fn in_a_house_it_finds_the_room() {
    let mut bench = Bench::of(Toy::village().shared());
    let [x, y, z] = HOUSE_AT;
    // Three meters above the ground everything is cut off, the ceiling too.
    let mut open = from(Side::Top, home(x, y, 0.0), 16.0);
    open.cut.above_ground = Some(3.0);
    bench.settle(&open);
    let cell = crate::toy::HALL;
    let floor = home(x + 2.5, y + 2.5, z);
    on(bench.found(floor), What::Room { cell }, floor, UP);
    assert_eq!(bench.found(floor).map(|h| h.cell), Some(cell));
    let chest = home(x + 0.5, y + 0.5, z + 2.0);
    on(
        bench.found(chest),
        What::Fixture { cell, index: 0 },
        chest,
        UP,
    );
    // With its roof on, that is all there is.
    bench.settle(&from(Side::Top, home(x, y, 0.0), 16.0));
    let roof = home(x + 2.5, y + 2.5, z + 5.0);
    let house = What::Building {
        block: HOME,
        index: 0,
    };
    on(bench.found(roof), house, roof, UP);
}
