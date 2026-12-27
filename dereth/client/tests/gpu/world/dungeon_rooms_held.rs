//! A dungeon's rooms drawn as they are held, room to room: a walk through Drudge Hideout's
//! portals to its far end and back. The rooms the player may step into next made ahead change no room held or
//! drawn and no pixel, and spare the step's frame the making; and a room taken in on a step brings
//! its furniture's bodies, which go with it when it is let go. A long walk through Holtburg's
//! dungeon and back draws the furniture of every room it takes in, those made again on the way
//! back included. A step in the training academy lights the rooms it takes in by their own lights.
//! Fixture: the retail dats' Drudge Hideout (landblock 0x019E), Holtburg's dungeon (0x01F6) and
//! the training academy (0x8602), and a hardware device.

use std::collections::BTreeSet;
use std::sync::Arc;

use dereth_client_runtime::objects::ObjectStream;
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::{CellId, Frame, LocalTime, Position, Quat};
use dereth_render::device::Gpu;
use dereth_scene::world_scene::{SceneReads, SceneWrites, WorldScene};

const DRUDGE: u16 = 0x019E;
const START: CellId = CellId(0x019E_0114);
/// Frames run after each step, as a walk across a room takes them.
const FRAMES_A_STEP: usize = 20;
/// Frames a body set down in a room is given to come to rest on its floor.
const FRAMES_TO_REST: usize = 120;

fn store() -> Arc<RetailDatStore> {
    Arc::new(crate::common::dat_store())
}

/// The hideout with a body standing in its room 0x0114; `ahead` makes the next rooms ahead.
fn scene(store: &Arc<RetailDatStore>, gpu: &mut Gpu, ahead: bool) -> WorldScene {
    scene_in(store, gpu, ahead, START)
}

/// A dungeon with a body standing in its room `start`.
fn scene_in(store: &Arc<RetailDatStore>, gpu: &mut Gpu, ahead: bool, start: CellId) -> WorldScene {
    let cfg = SceneConfig {
        landblock: start.landblock().0,
        start_cell: Some(start),
        particles: false,
        rooms_made_ahead: ahead,
        ..SceneConfig::default()
    };
    let mut scene = WorldScene::load(store, gpu, cfg).expect("the scene loads");
    let region = dereth_world_data::landblock::load_region(store).expect("the region");
    scene
        .attach_character(store, &region, gpu)
        .expect("the body is created");
    scene
}

/// One frame in the app's order; the frame's picture.
fn frame(
    store: &Arc<RetailDatStore>,
    gpu: &mut Gpu,
    scene: &mut WorldScene,
    stream: &mut ObjectStream,
    t: &mut f64,
) -> Vec<u8> {
    *t += 1.0 / 30.0;
    scene
        .sync_objects(store, gpu, stream)
        .expect("sync_objects");
    scene.update(
        Default::default(),
        Default::default(),
        LocalTime(*t),
        1.0 / 30.0,
    );
    scene.stream(store, gpu).expect("stream");
    scene.reserve_upload_arena(gpu).expect("the arena");
    gpu.begin_frame().expect("begin");
    scene.draw(gpu).expect("draw");
    gpu.end_frame().expect("end");
    gpu.capture().expect("capture").to_rgba()
}

/// A walk from 0x0114 through the hideout's portals to the room the most portals away and back.
fn path(store: &RetailDatStore) -> (Vec<CellId>, Vec<dereth_world_data::env_cells::DecodedCell>) {
    path_in(store, DRUDGE, START)
}

/// A walk from `start` through block `block`'s portals to the room the most portals away and back.
fn path_in(
    store: &RetailDatStore,
    block: u16,
    start: CellId,
) -> (Vec<CellId>, Vec<dereth_world_data::env_cells::DecodedCell>) {
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(store, block);
    let neighbours = |c: CellId| -> Vec<CellId> {
        decoded
            .iter()
            .find(|d| d.id == c)
            .map(|d| {
                d.cell
                    .portals
                    .iter()
                    .filter(|p| p.flags & 4 == 0)
                    .map(|p| CellId((c.0 & 0xFFFF_0000) | (p.other_cell_id & 0xFFFF)))
                    .collect()
            })
            .unwrap_or_default()
    };
    // Breadth first from the start: each room's way back.
    let mut from: std::collections::BTreeMap<CellId, CellId> = std::collections::BTreeMap::new();
    let mut todo = std::collections::VecDeque::from([start]);
    let mut last = start;
    from.insert(start, start);
    while let Some(c) = todo.pop_front() {
        last = c;
        for n in neighbours(c) {
            if let std::collections::btree_map::Entry::Vacant(e) = from.entry(n) {
                e.insert(c);
                todo.push_back(n);
            }
        }
    }
    let mut there = vec![last];
    while let Some(&c) = there.last() {
        let back = from[&c];
        if back == c {
            break;
        }
        there.push(back);
    }
    there.pop();
    there.reverse();
    let mut out = there.clone();
    out.extend(there.iter().rev().skip(1).copied());
    out.push(start);
    (out, decoded)
}

/// The middle of room `cell`'s corners, a point inside it.
fn middle(
    decoded: &[dereth_world_data::env_cells::DecodedCell],
    cell: CellId,
) -> dereth_primitives::Vec3 {
    let d = decoded.iter().find(|d| d.id == cell).expect("the room");
    let v = &d.structure.vertex_array.vertices;
    #[allow(clippy::cast_precision_loss)]
    let n = v.len().max(1) as f32;
    let (x, y, z) = v.iter().fold((0.0, 0.0, 0.0), |(x, y, z), p| {
        (x + p.position.x, y + p.position.y, z + p.position.z)
    });
    dereth_primitives::frame::localtoglobal(
        &d.cell.frame,
        dereth_primitives::Vec3::new(x / n, y / n, z / n),
    )
}

/// What one step leaves: the rooms held, the rooms drawn of them, and the picture.
#[derive(Debug, PartialEq)]
struct After {
    held: BTreeSet<u32>,
    drawn: BTreeSet<u32>,
    picture: Vec<u8>,
}

/// The walk on `scene`: each step's [`After`], and how many rooms the steps' own frames made.
/// `unhurried`: the rooms asked ahead are there before each step, as a walk across a room gives
/// them time to be; otherwise each step is taken on the frame after the last.
fn walk(
    store: &Arc<RetailDatStore>,
    gpu: &mut Gpu,
    scene: &mut WorldScene,
    steps: &[CellId],
    decoded: &[dereth_world_data::env_cells::DecodedCell],
    unhurried: bool,
) -> (Vec<After>, u64) {
    let mut stream = ObjectStream::new();
    let mut t = 1000.0;
    for _ in 0..FRAMES_A_STEP {
        frame(store, gpu, scene, &mut stream, &mut t);
    }
    let mut out = Vec::new();
    let mut made_on_steps = 0;
    for &next in steps {
        if unhurried {
            let WorldScene { world, draw } = &mut *scene;
            draw.wait_for_rooms_made_ahead(world);
            for _ in 0..FRAMES_A_STEP {
                frame(store, gpu, scene, &mut stream, &mut t);
            }
        }
        let origin = middle(decoded, next);
        scene
            .character
            .as_mut()
            .expect("a body")
            .set_position_simple(Position::new(next, Frame::new(origin, Quat::IDENTITY)));
        let made = scene.draw.stats.rooms_held_for_the_player;
        let picture = frame(store, gpu, scene, &mut stream, &mut t);
        made_on_steps += scene.draw.stats.rooms_held_for_the_player - made;
        let land = scene.character.as_ref().expect("a body").land();
        let held: BTreeSet<u32> = land.held_rooms().into_iter().map(|c| c.0).collect();
        let drawn = held
            .iter()
            .copied()
            .filter(|c| scene.cell_block_origin(CellId(*c)).is_some())
            .collect();
        out.push(After {
            held,
            drawn,
            picture,
        });
    }
    (out, made_on_steps)
}

/// Behaviour: none (an equivalence of two ways of making the same rooms inside the client, not a
/// retail claim)
///
/// **The rooms made ahead change no room held or drawn and no pixel, and spare the steps' frames
/// the making.** The same walk with the next rooms made ahead and without: after every step the
/// rooms held, the rooms drawn and the picture are the same; with them made ahead, the steps'
/// own frames make fewer rooms, and rooms made ahead are put in.
#[test]
fn rooms_made_ahead_change_no_room_held_or_drawn_and_spare_the_steps_frames() {
    let _gpu = crate::common::gpu_lock();
    let store = store();
    let (steps, decoded) = path(&store);
    let mut gpu = crate::common::test_gpu(320, 240);
    let mut on = scene(&store, &mut gpu, true);
    let (ahead, made_ahead) = walk(&store, &mut gpu, &mut on, &steps, &decoded, true);
    let put_in_ahead = on.draw.stats.rooms_drawn_made_ahead;
    drop(on);
    let mut gpu = crate::common::test_gpu(320, 240);
    let mut off = scene(&store, &mut gpu, false);
    let (made_now, made_on_frames) = walk(&store, &mut gpu, &mut off, &steps, &decoded, true);
    for (i, (a, b)) in ahead.iter().zip(&made_now).enumerate() {
        assert_eq!(a.held, b.held, "step {i}: the rooms held");
        assert_eq!(a.drawn, b.drawn, "step {i}: the rooms drawn");
        assert_eq!(a.held, a.drawn, "step {i}: every room held is drawn");
        assert!(a.picture == b.picture, "step {i}: the picture differs");
    }
    eprintln!(
        "rooms made on the steps' frames: {made_ahead} made ahead, {made_on_frames} without; \
         {put_in_ahead} put in made ahead"
    );
    assert!(made_on_frames > 0, "the walk took no room in");
    assert!(put_in_ahead > 0, "no room made ahead was put in");
    assert!(
        made_ahead < made_on_frames,
        "made ahead, the steps' frames made {made_ahead} rooms of {made_on_frames}"
    );
}

/// Behaviour: none (an equivalence of two ways of making the same rooms inside the client, not a
/// retail claim)
///
/// **A step taken before the rooms made ahead are there waits for them, and its frame makes
/// none.** The walk again, each step on the frame after the last, so that the rooms asked ahead
/// are still being made when the player steps: every step's rooms held, rooms drawn and picture
/// are those of the walk with nothing made ahead, the steps wait for the rooms asked, and the
/// steps' frames make no room of their own.
#[test]
fn a_step_taken_before_the_rooms_ahead_are_made_waits_for_them_and_makes_none_on_its_frame() {
    let _gpu = crate::common::gpu_lock();
    let store = store();
    let (steps, decoded) = path(&store);
    let mut gpu = crate::common::test_gpu(320, 240);
    let mut on = scene(&store, &mut gpu, true);
    let (ahead, made_ahead) = walk(&store, &mut gpu, &mut on, &steps, &decoded, false);
    let waited = on.draw.stats.steps_waited_for_rooms_ahead;
    drop(on);
    let mut gpu = crate::common::test_gpu(320, 240);
    let mut off = scene(&store, &mut gpu, false);
    let (made_now, made_on_frames) = walk(&store, &mut gpu, &mut off, &steps, &decoded, false);
    for (i, (a, b)) in ahead.iter().zip(&made_now).enumerate() {
        assert_eq!(a.held, b.held, "step {i}: the rooms held");
        assert_eq!(a.drawn, b.drawn, "step {i}: the rooms drawn");
        assert_eq!(a.held, a.drawn, "step {i}: every room held is drawn");
        assert!(a.picture == b.picture, "step {i}: the picture differs");
    }
    eprintln!(
        "steps taken at once: {waited} waited, {made_ahead} rooms made on their frames made ahead, \
         {made_on_frames} without"
    );
    assert!(made_on_frames > 0, "the walk took no room in");
    assert_eq!(made_ahead, 0, "the steps' frames made rooms of their own");
    assert!(waited > 0, "no step waited for the rooms asked ahead");
}

/// Behaviour: world.landblock-detail.a-room-taken-in-brings-its-furniture-and-lets-it-go-with-the-room
///
/// **A room taken in on a step has its furniture solid, and a room let go takes its furniture's
/// bodies with it.** On the walk, every room with placed furniture that a step takes in holds
/// bodies for it after the step, and every such room a step lets go holds none.
#[test]
fn a_room_taken_in_has_its_furniture_solid_and_one_let_go_takes_it_away() {
    let _gpu = crate::common::gpu_lock();
    let store = store();
    let (steps, decoded) = path(&store);
    let furnished: BTreeSet<u32> = decoded
        .iter()
        .filter(|d| d.cell.static_objects.iter().any(|o| o.id.0 >> 24 == 0x02))
        .map(|d| d.id.0)
        .collect();
    let mut gpu = crate::common::test_gpu(320, 240);
    let mut scene = scene(&store, &mut gpu, true);
    let mut stream = ObjectStream::new();
    let mut t = 1000.0;
    for _ in 0..FRAMES_A_STEP {
        frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
    }
    let held_now = |scene: &WorldScene| -> BTreeSet<u32> {
        let land = scene.character.as_ref().expect("a body").land();
        land.held_rooms().into_iter().map(|c| c.0).collect()
    };
    let (mut taken, mut let_go) = (0, 0);
    let mut before = held_now(&scene);
    for &next in &steps {
        let origin = middle(&decoded, next);
        scene
            .character
            .as_mut()
            .expect("a body")
            .set_position_simple(Position::new(next, Frame::new(origin, Quat::IDENTITY)));
        for _ in 0..2 {
            frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
        }
        let after = held_now(&scene);
        for room in after.difference(&before).filter(|r| furnished.contains(r)) {
            taken += 1;
            assert!(
                !scene.cell_static_handles(CellId(*room)).is_empty(),
                "{room:#010X} was taken in with no furniture"
            );
        }
        for room in before.difference(&after).filter(|r| furnished.contains(r)) {
            let_go += 1;
            assert!(
                scene.cell_static_handles(CellId(*room)).is_empty(),
                "{room:#010X} was let go and its furniture stayed"
            );
        }
        before = after;
    }
    assert!(taken > 0 && let_go > 0, "taken in {taken}, let go {let_go}");
}

/// Behaviour: world.landblock-detail.what-reaches-into-a-room-taken-in-later-is-solid-there
///
/// **What stands in a room held already is solid in a room taken in later that it reaches into.**
/// In the dungeon 0x7E02 the walk starts in a room that sees the room of a rock and not room
/// 0x01B1, which the rock reaches into. Once the walk has brought 0x01B1 in, the rock is among
/// the bodies registered there. Walked with the next rooms made ahead and with each made on the
/// step's frame.
#[test]
fn what_reaches_into_a_room_taken_in_later_is_registered_there() {
    const START: CellId = CellId(0x7E02_0209);
    const ROCKS_ROOM: CellId = CellId(0x7E02_0123);
    const LATER: CellId = CellId(0x7E02_01B1);
    const WAY: [u32; 9] = [
        0x7E02_01FD,
        0x7E02_01F1,
        0x7E02_01F3,
        0x7E02_01F2,
        0x7E02_01EF,
        0x7E02_01F0,
        0x7E02_01EE,
        0x7E02_01DD,
        0x7E02_01C6,
    ];
    let _gpu = crate::common::gpu_lock();
    let store = store();
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, 0x7E02);
    for ahead in [true, false] {
        let mut gpu = crate::common::test_gpu(320, 240);
        let mut scene = scene_in(&store, &mut gpu, ahead, START);
        let mut stream = ObjectStream::new();
        let mut t = 1000.0;
        for _ in 0..FRAMES_A_STEP {
            frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
        }
        let held = |scene: &WorldScene, room: CellId| {
            let land = scene.character.as_ref().expect("a body").land();
            land.held_rooms().contains(&room)
        };
        assert!(held(&scene, ROCKS_ROOM), "the rock's room is held");
        assert!(!held(&scene, LATER), "the later room is held");
        for next in WAY.map(CellId) {
            let origin = middle(&decoded, next);
            scene
                .character
                .as_mut()
                .expect("a body")
                .set_position_simple(Position::new(next, Frame::new(origin, Quat::IDENTITY)));
            for _ in 0..FRAMES_A_STEP {
                frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
            }
            assert!(held(&scene, ROCKS_ROOM), "the rock's room is let go");
        }
        assert!(held(&scene, LATER), "the later room is taken in");
        let world = &scene.character.as_ref().expect("a body").world;
        let from_the_rocks_room = world
            .cell_shadows()
            .filter(|(cell, _)| *cell == LATER)
            .flat_map(|(_, bodies)| bodies)
            .filter(|h| world.get(**h).is_some_and(|o| o.cell == Some(ROCKS_ROOM)))
            .count();
        assert!(
            from_the_rocks_room > 0,
            "rooms made ahead {ahead}: nothing of the rock's room is registered in {LATER:?}"
        );
    }
}

/// Behaviour: rendering.interior.a-room-taken-in-later-draws-what-reaches-into-it
///
/// **A room walked into draws what an arrival there draws.** In the dungeon 0x7E02 the walk
/// starts in a room that sees the room of a rock and not room 0x01B1, which the rock reaches
/// into, and brings 0x01B1 in on the way. At its end every piece of furniture in the rooms held is
/// drawn by the same rooms, and the frame's picture is the same, as where the character came
/// straight to that spot and every room was made at once. Walked with the next rooms made ahead
/// and with each made on the step's frame.
#[test]
fn a_room_walked_into_draws_what_reaches_into_it_as_one_arrived_in_does() {
    const START: CellId = CellId(0x7E02_0209);
    const ROCKS_ROOM: CellId = CellId(0x7E02_0123);
    const LATER: CellId = CellId(0x7E02_01B1);
    const WAY: [u32; 10] = [
        0x7E02_01FD,
        0x7E02_01F1,
        0x7E02_01F3,
        0x7E02_01F2,
        0x7E02_01EF,
        0x7E02_01F0,
        0x7E02_01EE,
        0x7E02_01DD,
        0x7E02_01C6,
        0x7E02_01B1,
    ];
    let _gpu = crate::common::gpu_lock();
    let store = store();
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, 0x7E02);
    // The rooms each piece in the rooms held is drawn by, and the last frame's picture.
    let look = |ahead: bool, start: CellId, way: &[u32]| {
        let mut gpu = crate::common::test_gpu(320, 240);
        let mut scene = scene_in(&store, &mut gpu, ahead, start);
        let mut stream = ObjectStream::new();
        let mut t = 1000.0;
        let mut picture = Vec::new();
        for next in std::iter::once(start).chain(way.iter().map(|&c| CellId(c))) {
            let origin = middle(&decoded, next);
            scene
                .character
                .as_mut()
                .expect("a body")
                .set_position_simple(Position::new(next, Frame::new(origin, Quat::IDENTITY)));
            for _ in 0..FRAMES_A_STEP {
                picture = frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
            }
        }
        // Set down once more among everything that is there now, the body comes to rest and the
        // camera with it.
        let spot = Position::new(LATER, Frame::new(middle(&decoded, LATER), Quat::IDENTITY));
        scene
            .character
            .as_mut()
            .expect("a body")
            .set_position_simple(spot);
        for _ in 0..FRAMES_TO_REST {
            picture = frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
            dereth_client_runtime::camera::update_viewer(
                &mut scene,
                Default::default(),
                LocalTime(t),
                1.0 / 30.0,
            );
        }
        let land = scene.character.as_ref().expect("a body").land();
        let held: BTreeSet<CellId> = land.held_rooms().into_iter().collect();
        assert!(held.contains(&LATER) && held.contains(&ROCKS_ROOM));
        let drawn_by: BTreeSet<(CellId, u32, CellId)> = scene
            .cell_static_parts()
            .into_iter()
            .flat_map(|p| p.registered.into_iter().map(move |r| (p.cell, p.part, r)))
            .collect();
        (held, drawn_by, picture)
    };
    let (held, arrived, arrived_picture) = look(true, LATER, &[]);
    assert!(
        arrived
            .iter()
            .any(|&(c, _, by)| (c, by) == (ROCKS_ROOM, LATER)),
        "nothing of the rock's room is drawn by the later room"
    );
    for ahead in [true, false] {
        let (walked_held, walked, walked_picture) = look(ahead, START, &WAY);
        assert_eq!(walked_held, held, "the rooms held");
        let missing: Vec<_> = arrived.difference(&walked).collect();
        let more: Vec<_> = walked.difference(&arrived).collect();
        assert!(
            missing.is_empty() && more.is_empty(),
            "rooms made ahead {ahead}: of {} pieces in another room, {} are not drawn there: {:?}; \
             {} more: {:?}",
            arrived.len(),
            missing.len(),
            &missing[..missing.len().min(5)],
            more.len(),
            &more[..more.len().min(5)]
        );
        let differ = walked_picture
            .as_chunks::<4>()
            .0
            .iter()
            .zip(arrived_picture.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(differ, 0, "rooms made ahead {ahead}: pixels that differ");
    }
}

/// Behaviour: rendering.interior.a-room-taken-in-later-draws-what-reaches-into-it
///
/// **A room is searched for what it hands to others again when rooms come and go.** One step in
/// the dungeon 0x6348 brings in room 0x0216, whose first piece reaches into 0x021E; made ahead, it
/// was searched for without that room and came out reaching none. In 0x00C1 an arrival at room
/// 0x01A2 first finds a piece of 0x011E in 0x012B through a room that it then lets go. After the
/// step into each every piece is drawn by the same rooms as after an arrival there.
#[test]
fn a_step_leaves_every_piece_drawn_by_the_rooms_an_arrival_leaves_it_drawn_by() {
    let _gpu = crate::common::gpu_lock();
    let store = store();
    for (from, to) in [(0x6348_0255, 0x6348_024E), (0x00C1_0122, 0x00C1_01A2)] {
        let way = [CellId(from), CellId(to)];
        let decoded = dereth_world_data::env_cells::EnvCellLoader::new()
            .load_block(&store, way[1].landblock().0);
        let drawn_by = |ahead: bool, way: &[CellId]| {
            let mut gpu = crate::common::test_gpu(64, 48);
            let mut scene = scene_in(&store, &mut gpu, ahead, way[0]);
            let mut stream = ObjectStream::new();
            let mut t = 1000.0;
            for &next in way {
                let spot = Position::new(next, Frame::new(middle(&decoded, next), Quat::IDENTITY));
                // Held where it is put: left to fall, it can land in the room beside.
                for _ in 0..FRAMES_A_STEP {
                    scene
                        .character
                        .as_mut()
                        .expect("a body")
                        .set_position_simple(spot);
                    frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
                }
                let at = scene.character.as_ref().expect("a body").position().cell;
                assert_eq!(at, next, "the body left the room");
            }
            scene
                .cell_static_parts()
                .into_iter()
                .flat_map(|p| p.registered.into_iter().map(move |r| (p.cell, p.part, r)))
                .collect::<BTreeSet<(CellId, u32, CellId)>>()
        };
        let arrived = drawn_by(true, &way[1..]);
        assert!(arrived.iter().any(|&(c, _, by)| c != by), "{to:08X}");
        for ahead in [true, false] {
            let walked = drawn_by(ahead, &way);
            let missing: Vec<_> = arrived.difference(&walked).take(5).collect();
            let more: Vec<_> = walked.difference(&arrived).take(5).collect();
            assert!(
                missing.is_empty() && more.is_empty(),
                "{from:08X} -> {to:08X}, rooms made ahead {ahead}: missing {missing:?}, more {more:?}"
            );
        }
    }
}

/// Behaviour: rendering.lighting.lamps-as-far-away-are-taken-in-the-rooms-own-order
///
/// **The lamps that light a room do not depend on the way to it.** Room 0x0144 of the dungeon
/// 0x0007 sees 78 lamps, of which 40 light it, and several stand exactly as far away as the last of
/// them. The step from 0x0133 finds some of those rooms there already and brings in the others; the
/// lamps taken, and their order, are those of an arrival.
#[test]
fn the_lamps_of_a_room_walked_into_are_those_of_an_arrival() {
    let _gpu = crate::common::gpu_lock();
    let store = store();
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, 0x0007);
    let lamps = |way: &[CellId]| {
        let mut gpu = crate::common::test_gpu(64, 48);
        let mut scene = scene_in(&store, &mut gpu, false, way[0]);
        let mut stream = ObjectStream::new();
        let mut t = 1000.0;
        for &next in way {
            let spot = Position::new(next, Frame::new(middle(&decoded, next), Quat::IDENTITY));
            scene
                .character
                .as_mut()
                .expect("a body")
                .set_position_simple(spot);
            for _ in 0..FRAMES_A_STEP {
                frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
            }
        }
        let at = scene.character.as_ref().expect("a body").position().cell;
        assert_eq!(Some(&at), way.last(), "the body stands in the last room");
        let pool = &scene.light_pools().statics;
        pool.iter()
            .map(|l| {
                let o = l.info.offset.origin;
                (l.cell_id, [o.x.to_bits(), o.y.to_bits(), o.z.to_bits()])
            })
            .collect::<Vec<_>>()
    };
    let arrived = lamps(&[CellId(0x0007_0144)]);
    assert_eq!(arrived.len(), 40, "the pool is full");
    assert_eq!(
        lamps(&[CellId(0x0007_0133), CellId(0x0007_0144)]),
        arrived,
        "the lamps walked to and arrived at"
    );
}

/// Holtburg's dungeon, and the room its portal in Holtburg leads to.
const HOLTBURG_DUNGEON: u16 = 0x01F6;
const HOLTBURG_DUNGEON_IN: CellId = CellId(0x01F6_0289);
/// Seconds a step of the long walk takes: over the walk, far longer than a room let go is kept.
const SECONDS_A_STEP: f64 = 5.0;
/// Frames run after each step of the long walk.
const FRAMES_A_LONG_STEP: usize = 4;

/// Behaviour: world.landblock-detail.a-room-taken-in-brings-its-furniture-and-lets-it-go-with-the-room
///
/// **A room taken in draws its furniture, and so does one taken in again after a long trip.** A
/// walk from Holtburg's dungeon's way in to its far end and back, a few seconds a room, so that the
/// rooms let go near the way in are freed before the walk comes back to them and are made again:
/// after every step, each batch of furniture in every room held draws its geometry at the levels
/// its pieces stand at, with a picture the device holds. Walked with the next rooms made ahead and
/// with each made on the step's frame.
#[test]
fn rooms_taken_in_draw_their_furniture_after_a_long_trip_and_back() {
    let _gpu = crate::common::gpu_lock();
    let store = store();
    let (steps, decoded) = path_in(&store, HOLTBURG_DUNGEON, HOLTBURG_DUNGEON_IN);
    let way_in = Position::new(
        HOLTBURG_DUNGEON_IN,
        Frame::new(middle(&decoded, HOLTBURG_DUNGEON_IN), Quat::IDENTITY),
    );
    for ahead in [true, false] {
        let mut gpu = crate::common::test_gpu(320, 240);
        let cfg = SceneConfig {
            landblock: HOLTBURG_DUNGEON,
            start_cell: Some(HOLTBURG_DUNGEON_IN),
            particles: false,
            rooms_made_ahead: ahead,
            ..SceneConfig::default()
        };
        let mut scene = WorldScene::load(&store, &mut gpu, cfg).expect("the scene loads");
        let region = dereth_world_data::landblock::load_region(&store).expect("the region");
        scene
            .attach_character(&store, &region, &mut gpu)
            .expect("the body is created");
        let mut stream = ObjectStream::new();
        let mut t = 1000.0;
        let mut not_drawn = Vec::new();
        let mut furnished_on_return = 0;
        let walk = std::iter::once(way_in).chain(
            steps
                .iter()
                .map(|&c| Position::new(c, Frame::new(middle(&decoded, c), Quat::IDENTITY))),
        );
        for (i, at) in walk.enumerate() {
            t += SECONDS_A_STEP;
            scene
                .character
                .as_mut()
                .expect("a body")
                .set_position_simple(at);
            for _ in 0..FRAMES_A_LONG_STEP {
                frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
            }
            let land = scene.character.as_ref().expect("a body").land();
            for room in land.held_rooms() {
                let draws = scene.draw.cell_static_draws(room);
                if i == steps.len() {
                    furnished_on_return += draws.iter().filter(|d| d.1 > 0).count();
                }
                for (drawn, at_levels, texture) in draws {
                    let live = texture.is_none_or(|s| gpu.texture_mip_levels(s).is_some());
                    if drawn != at_levels || !live {
                        not_drawn.push((i, room, drawn, at_levels, live));
                    }
                }
            }
        }
        let s = &scene.draw.stats;
        eprintln!(
            "made ahead {ahead}: {} steps; rooms put in made ahead {}, made on the frame {}, kept \
             {}; {} links given back; {furnished_on_return} batches of furniture held on return; \
             {} batches not drawn as they stand, {} of them on return",
            steps.len(),
            s.rooms_drawn_made_ahead,
            s.rooms_held_for_the_player,
            s.rooms_drawn_back,
            s.block_texture_releases,
            not_drawn.len(),
            not_drawn.iter().filter(|n| n.0 == steps.len()).count()
        );
        assert!(
            s.block_texture_releases > 0,
            "the premise: rooms let go were freed on the walk"
        );
        assert!(
            furnished_on_return > 0,
            "the premise: the rooms held back at the way in are furnished"
        );
        assert!(
            not_drawn.is_empty(),
            "made ahead {ahead}: furniture not drawn as it stands, (step, room, bytes drawn, bytes \
             at its levels, picture held): {:x?}",
            &not_drawn[..not_drawn.len().min(12)]
        );
    }
}

/// Behaviour: rendering.lighting.a-room-taken-in-on-a-step-is-lit-by-its-own-lights-on-that-frame
///
/// Two steps in the training academy, each into a room that sees rooms the one before does not:
/// after one frame the fixed lights kept are those of a player who was put down in the new room
/// with the block's rooms all held, and every room the step took in is lit as it is for them.
#[test]
fn a_step_between_rooms_lights_the_rooms_it_takes_in() {
    let _gpu = crate::common::gpu_lock();
    let store = store();
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, 0x8602);
    let seen = |id: u32| -> BTreeSet<u32> {
        let room = decoded.iter().find(|d| d.id.0 == id).expect("the room");
        room.cell
            .visible_cells
            .iter()
            .map(|c| 0x8602_0000 | u32::from(*c))
            .chain([id])
            .collect()
    };
    // The fixed lights and the rooms' light after a walk of `path`, a frame after its last step.
    let walk = |path: &[u32], whole: bool, rooms: &BTreeSet<u32>| {
        let mut gpu = crate::common::test_gpu(320, 240);
        let cfg = SceneConfig {
            landblock: 0x8602,
            start_cell: Some(CellId(path[0])),
            particles: false,
            whole_blocks_held: whole,
            ..SceneConfig::default()
        };
        let mut scene = WorldScene::load(&store, &mut gpu, cfg).expect("the scene loads");
        let region = dereth_world_data::landblock::load_region(&store).expect("the region");
        scene
            .attach_character(&store, &region, &mut gpu)
            .expect("the body is created");
        let mut stream = ObjectStream::new();
        let mut t = 1000.0;
        for (i, cell) in path.iter().enumerate() {
            let at = Position::new(
                CellId(*cell),
                Frame::new(middle(&decoded, CellId(*cell)), Quat::IDENTITY),
            );
            let body = scene.character.as_mut().expect("a body");
            body.set_position_simple(at);
            let last = i + 1 == path.len();
            for _ in 0..if last { 1 } else { FRAMES_A_STEP } {
                frame(&store, &mut gpu, &mut scene, &mut stream, &mut t);
            }
        }
        let at = scene.character.as_ref().expect("a body").position().cell.0;
        assert_eq!(Some(&at), path.last(), "the body stands in the last room");
        let lights: BTreeSet<(u32, [u32; 3])> = scene
            .light_pools()
            .statics
            .iter()
            .map(|l| {
                let o = l.info.offset.origin;
                (l.cell_id.0, [o.x.to_bits(), o.y.to_bits(), o.z.to_bits()])
            })
            .collect();
        let lit: Vec<(u32, Vec<[u8; 3]>)> = rooms
            .iter()
            .map(|c| {
                let v = scene.env_cell_burned_vertices(CellId(*c));
                (*c, v.into_iter().map(|v| v.2).collect())
            })
            .collect();
        (lights, lit)
    };
    for (from, to) in [(0x8602_018F, 0x8602_02D5), (0x8602_02BC, 0x8602_031D)] {
        let taken_in: BTreeSet<u32> = seen(to).difference(&seen(from)).copied().collect();
        let (lights, lit) = walk(&[from, to], false, &taken_in);
        let (lights_there, lit_there) = walk(&[to], true, &taken_in);
        assert!(lights_there.len() > 10, "{to:08X} is a room of many lights");
        assert_eq!(lights, lights_there, "{from:08X} -> {to:08X}: the lights");
        let dark: Vec<String> = lit
            .iter()
            .zip(&lit_there)
            .filter(|(a, b)| a != b)
            .map(|((c, _), _)| format!("{c:08X}"))
            .collect();
        assert!(
            lit_there
                .iter()
                .any(|(_, v)| v.iter().any(|c| *c != [0, 0, 0])),
            "{to:08X}: a room taken in is lit"
        );
        assert!(
            dark.is_empty(),
            "{from:08X} -> {to:08X}: of {} rooms taken in, lit otherwise: {dark:?}",
            lit.len()
        );
    }
}
