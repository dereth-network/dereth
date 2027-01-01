//! Land finer than retail's, as high here as the game has it.

use std::sync::Arc;

use dereth_primitives::Vec3;
use dereth_terrain::land::mesh::ground_height;
use glam::DVec2;
use lyceum_stage::{world, Look};

use crate::toy::{Toy, EAST, HOME, NORTH};
use crate::{settle, stage};

/// Where the point `(x, y)` of `block` is in the world, seen from above.
fn at(block: u16, x: f32, y: f32) -> DVec2 {
    world(u32::from(block) << 16, Vec3::new(x, y, 0.0)).truncate()
}

#[test]
fn a_finer_land_is_as_high_as_the_game_has_it() {
    let toy = Arc::new(Toy::finer());
    let stage = stage(&toy, &Look::default());
    for block in [HOME, NORTH, EAST] {
        let (land, region) = toy.land(block);
        for i in 0..2_000_u16 {
            let (x, y) = (f32::from(i % 97) * 1.97, f32::from(i % 89) * 2.13);
            let (height, _) = stage.ground(at(block, x, y)).expect("land");
            let there = ground_height(&land, &region, block, x, y);
            assert!(
                (height - there).abs() < 0.001,
                "{block:04X} {x} {y}: {height}, not {there}"
            );
        }
    }
}

#[test]
fn a_landblock_cut_otherwise_than_its_world_is_no_land() {
    let mut toy = Toy::village();
    toy.put_finer(NORTH);
    let stage = stage(&Arc::new(toy), &Look::default());
    assert!(stage.ground(at(HOME, 50.0, 50.0)).is_some());
    assert!(stage.ground(at(NORTH, 50.0, 50.0)).is_none());
}

#[test]
fn from_one_land_to_a_finer_and_back_the_ground_is_each_one_s_own() {
    let (level, finer) = (Arc::new(Toy::village()), Arc::new(Toy::finer()));
    let look = Look::default();
    let mut stage = stage(&level, &look);
    let point = at(HOME, 50.0, 70.0);
    let before = stage.ground(point);
    // A window goes on showing the picture it was given, whatever land is drawn on it.
    let shown = stage.picture().clone();
    let (land, region) = finer.land(HOME);
    let there = ground_height(&land, &region, HOME, 50.0, 70.0);
    for _ in 0..2 {
        stage.read(finer.clone());
        settle(&mut stage, &look);
        let (height, _) = stage.ground(point).expect("land");
        assert!((height - there).abs() < 0.001, "{height}, not {there}");
        assert!(*stage.picture() == shown);
        stage.read(level.clone());
        settle(&mut stage, &look);
        assert_eq!(stage.ground(point), before);
    }
}
