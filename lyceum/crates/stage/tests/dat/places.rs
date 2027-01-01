//! Where the files' own things stand.

use dereth_dat::RetailDatStore;
use dereth_primitives::frame::localtoglobal;
use dereth_primitives::Vec3;
use glam::DVec3;
use lyceum_stage::{world, Camera, Look, Place, Side, Stage, Stand, What};

use crate::game::{self, Game, Placed, Room};
use crate::{last, older, settle, SIZE};

/// Landblocks with much on them: towns, a fortress, a desert, a jungle, a graveyard and a shore.
const BUSY: [u16; 12] = [
    0xA9B4, 0xDA55, 0x7D64, 0xB5F0, 0xC6A9, 0x0903, 0xE74E, 0xF75C, 0x3032, 0x977B, 0xE5A4, 0x9EE5,
];

/// `placed` stands in `stage` just so, and is all of its kind.
fn stands(stage: &Stage, placed: &[Placed]) {
    for p in placed {
        assert_eq!(stage.stand(p.what), Some(p.stand), "{:?}", p.what);
    }
}

/// The camera from above over the whole of `block`.
fn over(block: u16) -> Look {
    Look {
        camera: Camera::Flat {
            side: Side::Top,
            turns: 0,
            center: world(u32::from(block) << 16, Vec3::new(96.0, 96.0, 0.0)),
            height: 180.0,
        },
        ..Look::default()
    }
}

fn everything_outdoors(stage: &Stage, store: &'static RetailDatStore) -> usize {
    let game = Game::new(store);
    let mut n = 0;
    for block in 0..=u16::MAX {
        let Some(info) = game.info(block) else {
            continue;
        };
        for (index, o) in (0..).zip(&info.objects) {
            let stand = stage
                .stand(What::Object { block, index })
                .expect("an object");
            assert_eq!((stand.frame, stand.model), (o.frame, Some(o.id)));
            n += 1;
        }
        for (index, b) in (0..).zip(&info.buildings) {
            let stand = stage
                .stand(What::Building { block, index })
                .expect("a building");
            assert_eq!((stand.frame, stand.model), (b.frame, Some(b.id)));
            n += 1;
        }
    }
    n
}

/// Behaviour: edit-content.map.every-object-and-building-outdoors-is-where-the-game-has-it
#[test]
fn every_object_and_building_of_the_world_stands_there() {
    let n = everything_outdoors(&last(), game::last());
    assert!(n > 40_000, "{n}");
    let n = everything_outdoors(&older(), game::older());
    assert!(n > 30_000, "{n}");
}

fn what_the_game_stands_outdoors(stage: &mut Stage, store: &'static RetailDatStore) {
    let game = Game::new(store);
    let blocks = BUSY.into_iter().chain((0..=u16::MAX).step_by(1_667));
    let mut grown = 0;
    for block in blocks {
        settle(stage, &over(block));
        let placed = game.outdoors(block);
        stands(stage, &placed);
        let growth = |p: &&Placed| matches!(p.what, What::Growth { .. });
        let index = u16::try_from(placed.iter().filter(growth).count()).expect("a few");
        assert_eq!(stage.stand(What::Growth { block, index }), None);
        grown += usize::from(index);
    }
    assert!(grown > 1_000, "{grown}");
}

#[test]
fn a_landblock_has_what_the_game_stands_and_grows_on_it() {
    what_the_game_stands_outdoors(&mut last(), game::last());
    what_the_game_stands_outdoors(&mut older(), game::older());
}

/// How many plants and rocks stand on `block`.
fn grown(stage: &Stage, block: u16) -> usize {
    (0..)
        .map_while(|index| stage.stand(What::Growth { block, index }))
        .count()
}

#[test]
fn what_grows_where_the_camera_was_goes_when_it_leaves() {
    let mut stage = last();
    let [here, there] = [0x0903, 0x9EE5];
    settle(&mut stage, &over(here));
    assert!(grown(&stage, here) > 0 && grown(&stage, there) == 0);
    settle(&mut stage, &over(there));
    assert!(grown(&stage, here) == 0 && grown(&stage, there) > 0);
    // And when files are read anew while it goes.
    stage.draw(&over(here), SIZE);
    assert!(grown(&stage, there) > 0, "not all in one picture");
    stage.read(game::last().clone());
    settle(&mut stage, &over(here));
    assert!(grown(&stage, here) > 0 && grown(&stage, there) == 0);
}

/// `box_around` holds the walls of all `rooms`, and no more than they and the ways through them.
fn as_large_as(box_around: Option<(DVec3, DVec3)>, rooms: &[Room]) {
    let around = |ways: bool| {
        let corners = rooms.iter().flat_map(|room| {
            let ways = room.ways.iter().filter(move |_| ways);
            let Stand { cell, frame, .. } = room.placed.stand;
            let faces = room.walls.iter().chain(ways).flat_map(|f| f.corners);
            faces.map(move |p| world(cell, localtoglobal(&frame, p)))
        });
        let low = corners.clone().reduce(DVec3::min);
        low.zip(corners.reduce(DVec3::max))
    };
    let Some((low, high)) = box_around else {
        assert_eq!(around(false), None);
        return;
    };
    let hair = DVec3::splat(1e-3);
    let (inner, outer) = (around(false).expect("walls"), around(true).expect("walls"));
    assert!((inner.0 + hair).cmpge(low).all() && (inner.1 - hair).cmple(high).all());
    assert!((outer.0 - hair).cmple(low).all() && (outer.1 + hair).cmpge(high).all());
}

fn rooms(stage: &mut Stage, store: &'static RetailDatStore, blocks: &[u16]) -> [usize; 2] {
    let game = Game::new(store);
    let mut seen = [0, 0];
    for &block in blocks {
        let rooms = game.rooms(block);
        let below = Look {
            place: Place::Dungeon(block),
            ..Look::default()
        };
        settle(stage, &below);
        for room in &rooms {
            stands(stage, &[room.placed]);
            stands(stage, &room.fixed);
            seen[usize::from(room.housed)] += 1;
        }
        as_large_as(stage.dungeon(block), &rooms);
        // Outdoors the houses' rooms are there still, and with another dungeon looked at this
        // one's are gone.
        settle(
            stage,
            &Look {
                place: Place::Dungeon(0),
                ..Look::default()
            },
        );
        for Room { placed, housed, .. } in rooms {
            let what = placed.what;
            assert_eq!(stage.stand(what).is_some(), housed, "{what:?}");
        }
    }
    seen
}

#[test]
fn rooms_and_what_is_fixed_in_them_stand_as_the_game_has_them() {
    // Every hundredth landblock that has rooms at all, and the towns.
    let some = |store: &'static RetailDatStore| -> Vec<u16> {
        let game = Game::new(store);
        let has = |b: &u16| game.info(*b).is_some_and(|i| i.num_cells > 0);
        let all: Vec<u16> = (0..=u16::MAX).filter(has).collect();
        let some = all.iter().step_by(100).copied();
        BUSY.into_iter()
            .chain([0x00D1, 0x8803, 0x01D9])
            .chain(some)
            .collect()
    };
    for (mut stage, store) in [(last(), game::last()), (older(), game::older())] {
        let [dungeon, housed] = rooms(&mut stage, store, &some(store));
        assert!(dungeon > 1_000 && housed > 500, "{dungeon} and {housed}");
    }
}
