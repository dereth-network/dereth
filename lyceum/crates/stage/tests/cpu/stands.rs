//! Where everything of the small world stands in the view, and as what.

use std::sync::Arc;

use dereth_primitives::frame::V3 as _;
use dereth_primitives::{DataId, Vec3};
use glam::DVec3;
use lyceum_stage::{
    landblock, read_picture, world, Camera, Cut, Look, Place, Side, Stand, Thing, What,
};

use crate::toy::{
    at, turned, Toy, BOX, BOX_AT, CHAMBER, HALL, HOME, HOUSE, HOUSE_AT, LEVEL, PIXELS, TOWER,
    TOWER_AT, VAULT, VAULT_AT,
};
use crate::{settle, stage};

fn object(index: u16) -> What {
    What::Object { block: HOME, index }
}

fn dungeon(block: u16) -> Look {
    Look {
        place: Place::Dungeon(block),
        ..Look::default()
    }
}

#[test]
fn what_the_files_stand_outdoors_stands_as_they_say() {
    let stage = stage(&Toy::village().shared(), &Look::default());
    let block = u32::from(HOME) << 16;
    let stands = |what, cell, frame, model| {
        let stand = Stand {
            cell: block | cell,
            frame,
            size: 1.0,
            model: Some(model),
        };
        assert_eq!(stage.stand(what), Some(stand), "{what:?}");
    };
    // Cells are counted from the south-west, north first.
    stands(object(0), 8 + 1 + 1, at(BOX_AT), BOX);
    stands(object(1), 2 * 8 + 1 + 1, turned(TOWER_AT, 90.0), TOWER);
    let house = What::Building {
        block: HOME,
        index: 0,
    };
    stands(house, 4 * 8 + 4 + 1, at(HOUSE_AT), HOUSE);
    assert_eq!(stage.stand(object(2)), None);
}

#[test]
fn a_house_has_the_rooms_its_doors_lead_to() {
    let mut stage = stage(&Toy::village().shared(), &Look::default());
    for (cell, frame) in [
        (HALL, at(HOUSE_AT)),
        (CHAMBER, at([HOUSE_AT[0], HOUSE_AT[1], LEVEL - 6.0])),
    ] {
        let stand = Stand {
            cell,
            frame,
            size: 1.0,
            model: None,
        };
        assert_eq!(stage.stand(What::Room { cell }), Some(stand));
        let fixed = Stand {
            model: Some(BOX),
            ..stand
        };
        assert_eq!(stage.stand(What::Fixture { cell, index: 0 }), Some(fixed));
    }
    // The dungeon is no part of it, and is read when it is looked at.
    let vault = What::Room { cell: VAULT };
    assert_eq!(stage.stand(vault), None);
    settle(&mut stage, &dungeon(HOME));
    assert_eq!(stage.stand(vault).map(|s| s.frame), Some(at(VAULT_AT)));
    assert!(stage.stand(What::Room { cell: HALL }).is_some());
    // It stays while the land is looked at, and goes when another is.
    settle(&mut stage, &Look::default());
    assert!(stage.stand(vault).is_some());
    settle(&mut stage, &dungeon(HOME + 1));
    assert_eq!(stage.stand(vault), None);
}

#[test]
fn a_dungeon_is_as_large_as_all_the_rooms_that_show() {
    let mut stage = stage(&Toy::village().shared(), &Look::default());
    assert_eq!(stage.dungeon(HOME), None);
    settle(&mut stage, &dungeon(HOME));
    // From the vault's floor and south-west corner to the hall's ceiling and north-east one.
    let ([x, y, z], [a, b, c]) = (VAULT_AT, HOUSE_AT);
    let corner = |x, y, z| world(VAULT, Vec3::new(x, y, z));
    let (low, high) = stage.dungeon(HOME).expect("a dungeon");
    let far = low.distance(corner(x - 10.0, y - 10.0, z))
        + high.distance(corner(a + 4.0, b + 4.0, c + 4.0));
    assert!(far < 1e-3, "{low} to {high}");
    settle(&mut stage, &dungeon(HOME + 1));
    assert_eq!(stage.dungeon(HOME), None);
}

#[test]
fn a_model_is_as_large_as_its_parts_at_rest() {
    let mut stage = stage(&Toy::village().shared(), &Look::default());
    let close = |id, center: [f32; 3], radius: f32| {
        let (c, r) = stage.bounds(id).expect("a model");
        let off = c
            .sub(Vec3::new(center[0], center[1], center[2]))
            .magnitude();
        assert!(off < 1e-4 && (r - radius).abs() < 1e-4, "{id:?}: {c:?} {r}");
    };
    let mut close = close;
    close(BOX, [0.0, 0.0, 1.0], 3.0_f32.sqrt());
    // Two meters of the lower box and one of the upper, which is half as large.
    close(TOWER, [0.0, 0.0, 1.5], (1.0 + 1.0 + 1.5 * 1.5_f32).sqrt());
}

#[test]
fn a_thing_stands_whatever_the_files_know_of_its_model() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    let unknown = DataId(0x0200_9999);
    for (number, model) in [(1, None), (2, Some(unknown)), (3, Some(TOWER))] {
        let thing = Thing {
            cell: u32::from(HOME) << 16 | 5,
            frame: turned([5.0, 100.0, LEVEL], 30.0),
            size: 1.5,
            model,
            ..Thing::default()
        };
        stage.set(number, Some(thing));
        settle(&mut stage, &look);
        let stand = Stand {
            cell: thing.cell,
            frame: thing.frame,
            size: 1.5,
            model,
        };
        assert_eq!(stage.stand(What::Thing(number)), Some(stand));
    }
    assert_eq!(stage.bounds(unknown), None);
}

#[test]
fn what_other_files_no_longer_have_is_gone() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    stage.mark(object(1), true, false);
    // The same land with nothing on it.
    let mut bare = Toy::default();
    bare.put_land(HOME, |_, _| (10, 0));
    stage.read(Arc::new(bare));
    settle(&mut stage, &look);
    for what in [
        object(0),
        object(1),
        What::Building {
            block: HOME,
            index: 0,
        },
        What::Room { cell: HALL },
        What::Fixture {
            cell: CHAMBER,
            index: 0,
        },
    ] {
        assert_eq!(stage.stand(what), None, "{what:?}");
    }
    // And there again with the files it is in.
    stage.read(Toy::village().shared());
    settle(&mut stage, &look);
    assert!(stage.stand(object(1)).is_some());
    assert!(stage.stand(What::Room { cell: CHAMBER }).is_some());
}

#[test]
fn a_place_in_a_landblock_is_one_in_the_world_and_back() {
    let at = Vec3::new(12.5, 180.25, -3.0);
    let there = world(0xA9B4_0123, at);
    let corner = DVec3::new(169.0 * 192.0, 180.0 * 192.0, 0.0);
    assert_eq!(there, corner + DVec3::new(12.5, 180.25, -3.0));
    assert_eq!(landblock(there), (0xA9B4, at));
    // Off the map, the nearest landblock and a place beyond its edge.
    let (block, at) = landblock(DVec3::new(-5.0, 255.0 * 192.0 + 7.0, 0.0));
    assert_eq!((block, at), (0x00FE, Vec3::new(-5.0, 199.0, 0.0)));
}

#[test]
fn what_lies_under_a_place_is_the_floor_of_its_room_or_the_land() {
    let mut stage = stage(&Toy::village().shared(), &Look::default());
    let [hx, hy, _] = HOUSE_AT;
    let under = |stage: &lyceum_stage::Stage, x: f32, y: f32, z: f32| {
        let hit = stage.under(world(HALL, Vec3::new(x, y, z)))?;
        assert!((hit.at.x - x).abs() < 1e-3 && (hit.at.y - y).abs() < 1e-3);
        Some((hit.what, hit.cell, hit.at.z.round()))
    };
    let room = |cell| What::Room { cell };
    // On the hall's floor, sunk into it a little, and above it.
    for z in [LEVEL, LEVEL - 0.3, LEVEL + 1.0] {
        let hall = Some((room(HALL), HALL, LEVEL));
        assert_eq!(under(&stage, hx + 2.0, hy, z), hall, "{z}");
    }
    let chamber = Some((room(CHAMBER), CHAMBER, LEVEL - 6.0));
    assert_eq!(under(&stage, hx + 2.0, hy, LEVEL - 5.0), chamber);
    let land = Some((What::Ground { block: HOME }, 0x1010_0001, LEVEL));
    assert_eq!(under(&stage, 10.0, 12.0, LEVEL + 30.0), land);
    assert_eq!(under(&stage, 10.0, 12.0, LEVEL - 5.0), None);
    // Down in the dungeon, once that is looked at.
    let [x, y, z] = VAULT_AT;
    assert_eq!(under(&stage, x, y, z + 1.0), None);
    settle(&mut stage, &dungeon(HOME));
    let vault = Some((room(VAULT), VAULT, z));
    assert_eq!(under(&stage, x + 3.0, y, z + 1.0), vault);
    assert_eq!(under(&stage, 10.0, 12.0, LEVEL), None, "there is no land");
}

#[test]
fn the_pointer_comes_down_on_the_highest_floor_the_cut_leaves() {
    let mut look = Look {
        camera: Camera::Flat {
            side: Side::Top,
            turns: 1,
            center: world(HALL, Vec3::new(HOUSE_AT[0], HOUSE_AT[1], LEVEL)),
            height: 60.0,
        },
        ..Look::default()
    };
    let mut stage = stage(&Toy::village().shared(), &look);
    let mut comes_down = |look: &Look, x: f32, y: f32| {
        settle(&mut stage, look);
        let lens = stage.lens().expect("a picture");
        let at = world(HALL, Vec3::new(x, y, LEVEL));
        let hit = stage.surface(lens.project(at).expect("in sight"))?;
        assert!(world(hit.cell, hit.at).truncate().distance(at.truncate()) < 1e-3);
        assert!(hit.normal.z > 0.99);
        Some((hit.cell, hit.at.z.round()))
    };
    let [hx, hy, _] = HOUSE_AT;
    assert_eq!(comes_down(&look, hx + 1.0, hy), Some((HALL, LEVEL)));
    assert_eq!(comes_down(&look, hx + 9.0, hy), Some((0x1010_0025, LEVEL)));
    look.cut = Cut::heights(f64::NEG_INFINITY, f64::from(LEVEL) - 1.0);
    let chamber = Some((CHAMBER, LEVEL - 6.0));
    assert_eq!(comes_down(&look, hx + 1.0, hy), chamber);
    assert_eq!(comes_down(&look, hx + 9.0, hy), None);
}

#[test]
fn a_dungeon_has_a_floor_for_every_room_that_lies_above_another() {
    let mut stage = stage(&Toy::village().shared(), &Look::default());
    assert_eq!(stage.floors(HOME), [0.0; 0]);
    settle(&mut stage, &dungeon(HOME));
    let level = f64::from(LEVEL);
    let vault = f64::from(VAULT_AT[2]);
    // The chamber lies higher than the vault but beside it, and the hall is right above it.
    assert_eq!(stage.floors(HOME), [vault, level]);
}

#[test]
fn a_picture_of_the_files_is_read_point_by_point() {
    let toy = Toy::village();
    let picture = read_picture(&toy, PIXELS).expect("it is there");
    assert_eq!((picture.width, picture.height), (16, 16));
    let points = picture.levels[0].as_chunks::<4>().0;
    assert_eq!(points.len(), 256);
    for (i, point) in points.iter().enumerate() {
        let solid = if i % 16 < 8 { 0 } else { 255 };
        assert_eq!(*point, [200, 200, 40, solid], "{i}");
    }
    // Neither a model nor what isn't there is a picture.
    for id in [BOX, DataId(PIXELS.0 + 1)] {
        assert!(read_picture(&toy, id).is_none());
    }
}
