//! The rooms the body's physics holds are the rooms the window draws: the rooms the buildings of
//! the nearest blocks name, the ones it grows objects for, and the player's own room and the rooms
//! it sees wherever its block is; in a room that does not see outside, those alone. Counted at
//! Holtburg and at a town with many rooms, on a walk that brings a block into the nearest ones, off
//! a dungeon whose window has walked off its block, for a position naming a room two blocks out,
//! in a dungeon, room to room through one, at a town over a dungeon going down into it and back,
//! and on converted lands of two converter revisions.
//! Fixture: the retail dats (Holtburg 0xA9B4, 0x7D64, the training academy 0x8602, Drudge
//! Hideout 0x019E, the town over a dungeon 0x200F), overlays of a land record made for the test,
//! a body built with no device.

use super::*;
use dereth_physics::LandSource as _;
use dereth_primitives::{Frame, LandblockId, Position, Quat};
use dereth_world_data::land_source::DatLandSource;

fn retail_store() -> std::sync::Arc<RetailDatStore> {
    std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }))
}

fn land_of(ws: &WorldState) -> std::sync::Arc<DatLandSource> {
    std::sync::Arc::clone(ws.character.as_ref().expect("a body").land())
}

fn id_of((bx, by): (i32, i32)) -> LandblockId {
    LandblockId(block_id(bx, by).expect("a block of the world"))
}

/// The rooms of `block` the land source holds.
fn solid_rooms(land: &DatLandSource, block: LandblockId) -> std::collections::BTreeSet<u32> {
    let base = u32::from(block.0) << 16;
    (0x0100..0x1000_u32)
        .map(|k| base | k)
        .filter(|&k| land.env_cell(CellId(k)).is_some())
        .collect()
}

/// The room `cell` and the rooms its record says it sees.
fn room_and_what_it_sees(store: &RetailDatStore, cell: CellId) -> std::collections::BTreeSet<u32> {
    let decoded =
        dereth_world_data::env_cells::EnvCellLoader::new().load_block(store, cell.landblock().0);
    let own = decoded
        .iter()
        .find(|d| d.id == cell)
        .expect("the room is in the dat");
    let base = cell.0 & 0xFFFF_0000;
    std::iter::once(cell.0)
        .chain(own.cell.visible_cells.iter().map(|&c| base | u32::from(c)))
        .collect()
}

/// A walk: the body is put at `to`, the window follows it, and what it asks for is built.
fn walk(
    ws: &mut WorldState,
    residency: &mut BlockResidency,
    store: &RetailDatStore,
    cfg: &SceneConfig,
    to: Position,
) {
    ws.character
        .as_mut()
        .expect("a body")
        .set_position_simple(to);
    if let (_, Some(actions)) = crate::world_step::recenter(ws, cfg) {
        let _ = residency.queue(ws, cfg, &actions);
    }
    residency.stream(ws, store, cfg);
}

/// Behaviour: world.landblock-detail.only-the-nearest-blocks-and-the-players-room-hold-their-rooms
///
/// **The rooms the body can stand in are the rooms the window draws.** At Holtburg the window of
/// 7x7 and of 5x5 blocks holds 152 rooms solid, the rooms of the nine nearest blocks, which are
/// the rooms it draws, and the building shells of those nine; every block beyond them is in the
/// window and holds no room. At 0x7D64, 188. The game holds the rooms of a block only at full
/// detail, the viewer's block and the ring round it, and its buildings' rooms are these (each
/// one is on a building's list of the rooms it shows).
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_rooms_held_solid_are_the_rooms_of_the_nearest_blocks() {
    let store = retail_store();
    for (landblock, radius, rooms) in [
        (0xA9B4u16, 3u32, 152usize),
        (0xA9B4, 2, 152),
        (0x7D64, 3, 188),
    ] {
        let cfg = SceneConfig {
            landblock,
            character: true,
            land_radius: radius,
            scenery_radius: 1,
            ..SceneConfig::default()
        };
        let (ws, residency) = load(&store, &cfg).expect("the world loads");
        let land = land_of(&ws);
        // The oracle: a land source given only the blocks the window grows objects for.
        let oracle = DatLandSource::new(std::sync::Arc::clone(&store), residency.region())
            .expect("the land source");
        let (mut near, mut far) = (0, 0);
        for (&b, r) in &residency.blocks {
            if r.with_objects {
                near += 1;
                oracle.load_block_cells(id_of(b));
            } else {
                far += 1;
                assert!(
                    land.landblock_resident(id_of(b)) && !land.holds_rooms_of(id_of(b)),
                    "{landblock:04X} r{radius}: {b:?} beyond the nearest blocks holds its rooms"
                );
                assert!(
                    solid_rooms(&land, id_of(b)).is_empty(),
                    "{landblock:04X} r{radius}: a room of {b:?} is solid"
                );
            }
        }
        eprintln!(
            "{landblock:04X} r{radius}: {near} nearest blocks, {far} beyond; {} rooms solid, {} \
             shells",
            land.resident_cells(),
            land.resident_buildings()
        );
        assert_eq!(near, 9, "{landblock:04X}: the nearest blocks are the 3x3");
        assert!(
            far > 0,
            "{landblock:04X} r{radius}: nothing beyond the nearest blocks"
        );
        assert_eq!(
            land.resident_cells(),
            rooms,
            "{landblock:04X} r{radius}: rooms solid"
        );
        assert_eq!(
            land.resident_cells(),
            oracle.resident_cells(),
            "{landblock:04X} r{radius}: the rooms solid are the nearest blocks' rooms"
        );
        assert_eq!(
            land.resident_buildings(),
            oracle.resident_buildings(),
            "{landblock:04X} r{radius}: the building shells are the nearest blocks' shells"
        );
    }
}

/// Behaviour: world.landblock-detail.only-the-nearest-blocks-and-the-players-room-hold-their-rooms
///
/// **A block coming into the nearest blocks holds its buildings' rooms from the step that builds
/// it, with its drawing, and the body is a block away from them then.** Walking south from
/// Holtburg into 0xA9B3 brings 0xA9B2, two buildings and 27 rooms, into the nearest blocks: before
/// the walk none of its rooms is solid, after it the 25 its buildings' doorways name are, and the
/// two no building names are not; the body, just over the block line, stands at least 100 m from
/// every one of them.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_block_coming_into_the_nearest_blocks_holds_its_rooms_from_its_build() {
    const PROMOTED: LandblockId = LandblockId(0xA9B2);
    let store = retail_store();
    let cfg = SceneConfig {
        landblock: 0xA9B4,
        character: true,
        land_radius: 3,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
    let land = land_of(&ws);
    assert!(
        land.landblock_resident(PROMOTED) && solid_rooms(&land, PROMOTED).is_empty(),
        "0xA9B2 is held, two blocks out, without its rooms"
    );
    let ground = land
        .ground_height(LandblockId(0xA9B3), 96.0, 190.0)
        .expect("the ground");
    let at = Position::new(
        LandblockId(0xA9B3).cell(1),
        Frame::new(Vec3::new(96.0, 190.0, ground + 0.5), Quat::IDENTITY),
    );
    walk(&mut ws, &mut residency, &store, &cfg, at);
    assert_eq!(
        ws.viewer_block(),
        Some((0xA9, 0xB3)),
        "the window followed the walk"
    );
    let solid = solid_rooms(&land, PROMOTED);
    assert_eq!(
        solid,
        *land.building_rooms_of(PROMOTED),
        "0xA9B2's buildings' rooms are solid once it is built"
    );
    assert_eq!(solid.len(), 25, "the rooms its buildings name");
    // Where the body stands and where each room is, in the same world coordinates.
    let global = |block: u16, p: Vec3| {
        (
            f32::from(block >> 8) * 192.0 + p.x,
            f32::from(block & 0xFF) * 192.0 + p.y,
        )
    };
    let body = global(0xA9B3, Vec3::new(96.0, 190.0, 0.0));
    let nearest = solid
        .iter()
        .map(|&k| {
            let g = land.env_cell(CellId(k)).expect("solid");
            let o = global(PROMOTED.0, g.frame.origin);
            dereth_primitives::num::math::hypotf(o.0 - body.0, o.1 - body.1)
        })
        .fold(f32::MAX, f32::min);
    eprintln!("the nearest room of 0xA9B2 is {nearest:.1} m from the body");
    assert!(
        nearest >= 100.0,
        "a room of the new block is {nearest:.1} m from the body"
    );
}

/// Behaviour: rendering.indoor.the-players-room-and-what-it-sees-are-held-whatever-block-owns-them
///
/// **The player's room and the rooms it sees are solid wherever the window stands, and only
/// those.** With the window let walk off the training academy (the indoor viewpoint gate off),
/// the academy is no longer one of the nearest blocks and holds none of its rooms, but the room
/// the player stands in and the rooms on its list are solid, and no other room of the academy.
/// When the player is put in another room, not on that list, that room and its list are taken
/// and the first room's let go, as the game does on every change of the player's cell.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_players_room_and_what_it_sees_are_solid_off_the_nearest_blocks() {
    const ACADEMY: LandblockId = LandblockId(0x8602);
    let store = retail_store();
    let first = CellId(0x8602_0102);
    let cfg = SceneConfig {
        landblock: ACADEMY.0,
        character: true,
        start_cell: Some(first),
        indoor_viewpoint_gate: false,
        land_radius: 3,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
    let land = land_of(&ws);
    assert_eq!(
        ws.character.as_ref().expect("a body").position().cell,
        first,
        "the body stands in the academy's room"
    );
    let at = ws.character.as_ref().expect("a body").position();
    walk(&mut ws, &mut residency, &store, &cfg, at);
    let window = ws.viewer_block().expect("a window");
    let apart = (window.0 - 0x86).abs().max((window.1 - 0x02).abs());
    assert!(
        apart >= 2,
        "the window is {apart} block(s) from the academy"
    );
    assert!(!land.holds_rooms_of(ACADEMY), "the academy holds its rooms");
    assert_eq!(
        solid_rooms(&land, ACADEMY),
        room_and_what_it_sees(&store, first),
        "the academy's solid rooms are the player's room and what it sees"
    );

    // Another room, off the first one's list.
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, ACADEMY.0);
    let seen = room_and_what_it_sees(&store, first);
    let other = decoded
        .iter()
        .find(|d| !seen.contains(&d.id.0) && d.cell.flags & 1 == 0)
        .expect("a room the first does not see");
    let to = Position::new(
        other.id,
        Frame::new(other.cell.frame.origin, Quat::IDENTITY),
    );
    walk(&mut ws, &mut residency, &store, &cfg, to);
    // The point is found in the room that holds it among the room sent to and the rooms it sees.
    let now = ws.character.as_ref().expect("a body").position().cell;
    assert!(
        room_and_what_it_sees(&store, other.id).contains(&now.0),
        "the body stands in {now:x?}, a room {:x?} does not see",
        other.id
    );
    assert_eq!(
        solid_rooms(&land, ACADEMY),
        room_and_what_it_sees(&store, now),
        "the academy's solid rooms are the new room and what it sees"
    );
    assert!(
        residency.rooms_released.rooms_let_go > 0,
        "nothing was let go"
    );
}

/// Behaviour: rendering.indoor.a-viewer-in-a-room-not-drawn-sees-the-world-from-outdoors
///
/// **A position naming a room two blocks out finds no room, and reading it loads nothing.** The
/// window round Holtburg holds 0xA9B2 without its rooms; the position adjustment a body, the camera
/// or a server position takes answers no cell for its first room, and the land source has decoded
/// no room more for asking, as the game's cell lookup never loads a room.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_position_naming_a_room_not_held_finds_no_room_and_loads_nothing() {
    let store = retail_store();
    let cfg = SceneConfig {
        landblock: 0xA9B4,
        character: true,
        land_radius: 2,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (ws, _residency) = load(&store, &cfg).expect("the world loads");
    let land = land_of(&ws);
    let room = CellId(0xA9B2_0100);
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, 0xA9B2);
    let d = decoded
        .iter()
        .find(|d| d.id == room)
        .expect("the room is in the dat");
    let pos = Position::new(room, Frame::new(d.cell.frame.origin, Quat::IDENTITY));
    let loaded = land.cell_stats().loaded;
    let c = ws.character.as_ref().expect("a body");
    assert!(
        c.world.adjust_position(&pos, Vec3::ZERO).is_none(),
        "the position found a room two blocks out"
    );
    assert!(land.env_cell(room).is_none(), "the room is held");
    assert_eq!(land.cell_stats().loaded, loaded, "asking loaded rooms");
}

/// Behaviour: rendering.indoor.a-viewer-in-a-room-not-drawn-sees-the-world-from-outdoors
///
/// **An object sent into a room of a block beyond the nearest ones waits out of the world, and
/// stands in its room once its block comes into them.** A portal created in a room of 0xA9B2, two
/// blocks south of Holtburg, is held with no cell; the player walks one block south, 0xA9B2 is
/// built with its objects, and the portal stands where it was sent.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn an_object_sent_into_a_room_beyond_the_nearest_blocks_waits_and_enters_when_they_reach_it() {
    use dereth_primitives::LocalTime;
    const PORTAL: ObjectId = ObjectId(0x7000_0001);
    let store = retail_store();
    let cfg = SceneConfig {
        landblock: 0xA9B4,
        character: true,
        land_radius: 3,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
    let land = land_of(&ws);
    // A room of 0xA9B2 seen from outside, and its floor, read beside the body's land.
    let probe = DatLandSource::new(std::sync::Arc::clone(&store), residency.region())
        .expect("the land source");
    probe.load_block_cells(LandblockId(0xA9B2));
    let room = dereth_world_data::env_cells::EnvCellLoader::new()
        .load_block(&store, 0xA9B2)
        .into_iter()
        .filter(|d| d.cell.flags & 1 != 0)
        .find_map(|d| crate::travel::middle(&probe, d.id))
        .expect("a room of 0xA9B2 with a floor");
    let mut stream = crate::objects::ObjectStream::new();
    let mut counters = crate::world_objects::ObjectCounters::default();
    let now = std::cell::Cell::new(2.0);
    let mut frames = |ws: &mut WorldState, stream: &mut crate::objects::ObjectStream, n: u32| {
        for _ in 0..n {
            now.set(now.get() + 1.0 / 20.0);
            let now = now.get();
            ws.last_object_time = now;
            crate::world_objects::sync_objects(
                ws,
                &store,
                &cfg,
                stream,
                &mut counters,
                &mut crate::world_objects::NoAppearance,
            )
            .expect("the objects synchronise");
            let c = ws.character.as_mut().expect("a body");
            stream.sync_physics_at(&store, &mut c.world, LocalTime(now));
            c.update(LocalTime(now));
            stream.publish_physics_cells(&mut c.world);
        }
    };
    let cell_of = |ws: &WorldState| {
        let c = ws.character.as_ref().expect("a body");
        c.world
            .by_object_id(PORTAL)
            .and_then(|h| c.world.get(h))
            .and_then(|b| b.cell)
    };
    stream.apply_event(
        &super::tests::portal_created_at(PORTAL, room),
        LocalTime(now.get()),
    );
    frames(&mut ws, &mut stream, 20);
    assert!(stream.presence(PORTAL).is_some(), "the portal is held");
    assert_eq!(
        cell_of(&ws),
        None,
        "the portal stands in a room two blocks out"
    );
    assert!(land.env_cell(room.cell).is_none(), "the room is solid");

    let ground = land
        .ground_height(LandblockId(0xA9B3), 96.0, 190.0)
        .expect("the ground");
    let at = Position::new(
        LandblockId(0xA9B3).cell(1),
        Frame::new(Vec3::new(96.0, 190.0, ground + 0.5), Quat::IDENTITY),
    );
    walk(&mut ws, &mut residency, &store, &cfg, at);
    frames(&mut ws, &mut stream, 20);
    // In its room, or the room beside it the point it was sent to falls in.
    let stood = cell_of(&ws).expect("the portal stands in the world");
    assert!(
        room_and_what_it_sees(&store, room.cell).contains(&stood.0),
        "the portal stands in {stood:?}, not by its room {:?}",
        room.cell
    );
}

/// The rooms of `block` held, as full ids.
fn held_in(land: &DatLandSource, block: u16) -> std::collections::BTreeSet<u32> {
    land.held_rooms_in(LandblockId(block))
        .into_iter()
        .map(|c| c.0)
        .collect()
}

/// Every room held, as full ids.
fn held_all(land: &DatLandSource) -> std::collections::BTreeSet<u32> {
    land.held_rooms().into_iter().map(|c| c.0).collect()
}

/// Put the body on a point of room `cell`'s floor (the middle of its corners where it has none)
/// and let the window settle on it.
fn step_into(
    ws: &mut WorldState,
    residency: &mut BlockResidency,
    store: &RetailDatStore,
    cfg: &SceneConfig,
    decoded: &[dereth_world_data::env_cells::DecodedCell],
    cell: CellId,
) -> CellId {
    let d = decoded
        .iter()
        .find(|d| d.id == cell)
        .expect("the room is in the dat");
    land_of(ws).hold_rooms_for(cell);
    let at = ws.standable_point(cell).unwrap_or_else(|| {
        let v = &d.structure.vertex_array.vertices;
        #[allow(clippy::cast_precision_loss)]
        let n = v.len().max(1) as f32;
        let sum = v.iter().fold(Vec3::ZERO, |s, p| {
            Vec3::new(s.x + p.position.x, s.y + p.position.y, s.z + p.position.z)
        });
        dereth_primitives::frame::localtoglobal(
            &d.cell.frame,
            Vec3::new(sum.x / n, sum.y / n, sum.z / n),
        )
    });
    let to = Position::new(cell, Frame::new(at, Quat::IDENTITY));
    walk(ws, residency, store, cfg, to);
    ws.character.as_ref().expect("a body").position().cell
}

/// Drudge Hideout's room 0x0114, and the dungeon's block.
const DRUDGE: LandblockId = LandblockId(0x019E);
const DRUDGE_ROOM: CellId = CellId(0x019E_0114);

/// Behaviour: world.landblock-detail.in-a-dungeon-only-the-players-room-and-the-rooms-it-sees-are-held
///
/// **In a dungeon the rooms held are the player's room and the rooms it sees, and no others.**
/// Standing in a room of Drudge Hideout, which sees no outside, the body's land holds that room
/// and every room on its list, in every block: not the dungeon's other rooms, nor the rooms of
/// the dungeons in the blocks beside it.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn in_a_dungeon_the_rooms_held_are_the_players_room_and_the_rooms_it_sees() {
    let store = retail_store();
    let cfg = SceneConfig {
        landblock: DRUDGE.0,
        character: true,
        start_cell: Some(DRUDGE_ROOM),
        land_radius: 2,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
    stand_at_start_cell(&mut ws, &store, &cfg);
    residency.stream(&mut ws, &store, &cfg);
    let land = land_of(&ws);
    let at = ws.character.as_ref().expect("a body").position().cell;
    assert_eq!(at.landblock(), DRUDGE, "the body stands in the dungeon");
    assert!(land.in_a_dungeon(), "its room sees no outside");
    assert_eq!(held_all(&land), room_and_what_it_sees(&store, at));
}

/// Behaviour: world.landblock-detail.each-step-between-rooms-takes-in-and-lets-go-only-the-difference
///
/// **Each step from room to room takes in the rooms the new room sees that were not held, and
/// lets go of those the old room saw that the new one does not, and reads no block whole.** A walk
/// of twenty steps through Drudge Hideout's portals: after each, the rooms held are the new room
/// and its list; the rooms taken in are the difference, each read on its own or taken back from
/// those kept; the rooms let go are the other difference; and the land reads no block's rooms
/// whole.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn each_step_between_rooms_takes_in_and_lets_go_only_the_difference() {
    let store = retail_store();
    let cfg = SceneConfig {
        landblock: DRUDGE.0,
        character: true,
        start_cell: Some(DRUDGE_ROOM),
        land_radius: 2,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
    stand_at_start_cell(&mut ws, &store, &cfg);
    residency.stream(&mut ws, &store, &cfg);
    let land = land_of(&ws);
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, DRUDGE.0);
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
    let blocks_read = land.cell_stats().blocks;
    let mut at = ws.character.as_ref().expect("a body").position().cell;
    let mut been = std::collections::BTreeSet::from([at]);
    let mut moved = 0;
    for step in 0..20 {
        let options = neighbours(at);
        let Some(next) = options
            .iter()
            .copied()
            .find(|n| !been.contains(n))
            .or_else(|| options.first().copied())
        else {
            break;
        };
        let before = held_all(&land);
        let (read, back) = land.rooms_read_and_taken_back();
        let let_go = land.rooms_let_go();
        let now = step_into(&mut ws, &mut residency, &store, &cfg, &decoded, next);
        been.insert(now);
        let after = held_all(&land);
        let wanted = room_and_what_it_sees(&store, now);
        assert_eq!(after, wanted, "step {step} into {now:x?}: the rooms held");
        let (read2, back2) = land.rooms_read_and_taken_back();
        assert_eq!(
            (read2 - read) + (back2 - back),
            wanted.difference(&before).count() as u64,
            "step {step}: the rooms taken in are those not held before"
        );
        assert_eq!(
            land.rooms_let_go() - let_go,
            before.difference(&wanted).count() as u64,
            "step {step}: the rooms let go are those the new room does not see"
        );
        moved += usize::from(now != at);
        at = now;
    }
    assert!(moved >= 10, "the walk moved {moved} times");
    assert_eq!(
        land.cell_stats().blocks,
        blocks_read,
        "a block's rooms were read whole"
    );
}

/// The town over a dungeon in 0x200F, its one building's rooms, and a room of its dungeon.
const TOWN: LandblockId = LandblockId(0x200F);

/// Behaviour: world.landblock-detail.a-nearest-block-holds-only-its-buildings-rooms
///
/// **Outdoors, a block at full detail holds the rooms its buildings' doorways name, and not the
/// dungeon beneath it.** At 0x200F, a town over a dungeon of 2,457 rooms, the body standing
/// outdoors holds the block's 11 building rooms and none of the dungeon's.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn outdoors_a_town_over_a_dungeon_holds_its_buildings_rooms_alone() {
    let store = retail_store();
    let cfg = SceneConfig {
        landblock: TOWN.0,
        character: true,
        land_radius: 2,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
    residency.stream(&mut ws, &store, &cfg);
    let land = land_of(&ws);
    assert!(
        ws.character.as_ref().expect("a body").position().cell.0 & 0xFFFF < 0x100,
        "the body stands outdoors"
    );
    let buildings = (*land.building_rooms_of(TOWN)).clone();
    assert_eq!(buildings.len(), 11, "the town's building rooms");
    assert_eq!(held_in(&land, TOWN.0), buildings);
}

/// Behaviour: world.landblock-detail.in-a-dungeon-only-the-players-room-and-the-rooms-it-sees-are-held
///
/// **Going down into a dungeon lets the buildings' rooms go, and coming back up holds them
/// again.** At 0x200F, put in a room of the dungeon under the town, the town's building rooms go
/// but those the room sees; put back outdoors, they are held again, and the dungeon's rooms go.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn building_rooms_go_while_the_player_is_in_a_dungeon_and_come_back_on_leaving() {
    let store = retail_store();
    let cfg = SceneConfig {
        landblock: TOWN.0,
        character: true,
        land_radius: 2,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
    residency.stream(&mut ws, &store, &cfg);
    let land = land_of(&ws);
    let outdoors = ws.character.as_ref().expect("a body").position();
    let buildings = (*land.building_rooms_of(TOWN)).clone();
    assert_eq!(held_in(&land, TOWN.0), buildings);
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, TOWN.0);
    let down = decoded
        .iter()
        .find(|d| {
            d.cell.flags & 1 == 0 && !buildings.contains(&d.id.0) && !d.cell.portals.is_empty()
        })
        .expect("a dungeon room")
        .id;
    let now = step_into(&mut ws, &mut residency, &store, &cfg, &decoded, down);
    assert!(land.in_a_dungeon(), "{now:x?} sees no outside");
    assert_eq!(held_all(&land), room_and_what_it_sees(&store, now));
    walk(&mut ws, &mut residency, &store, &cfg, outdoors);
    assert!(!land.in_a_dungeon());
    assert_eq!(
        held_in(&land, TOWN.0),
        buildings,
        "the building rooms are held again"
    );
}

/// A store of the retail files with an overlay whose land record says converter revision
/// `revision`, laid over them in `dir`.
fn store_on_a_land_of_revision(
    dir: &std::path::Path,
    revision: u32,
) -> std::sync::Arc<RetailDatStore> {
    let world = dereth_dat::overlay::land_world("World", revision * 1000 + 4);
    let folder = dereth_dat::overlay::OverlayDir::new(dir).expect("a folder");
    let portal = dereth_dat::ModernDat::Portal;
    let base = dereth_dat::DatFile::open(&dereth_dat::testing::dat_dir().join(portal.file_name()))
        .expect("the portal file");
    let mut w = dereth_dat::overlay::OverlayWriter::open_or_create(
        &folder.container(dereth_dat::ModernDat::Portal),
        &base,
        portal.file_name(),
        &world,
        0,
    )
    .expect("an overlay");
    let record = dereth_pack::land::BuiltLand {
        format: 1,
        revision,
        recipe: "aa".into(),
        recipe_generation: 4,
        land: revision * 1000 + 4,
        world: world.clone(),
        content: "bb".into(),
    }
    .record();
    w.put(
        dereth_primitives::DataId(dereth_world_data::land_source::LAND_RECORD),
        &record,
        1,
        2,
        0,
    )
    .expect("the record");
    w.add_iteration(2, 0).expect("its iteration");
    w.flush(0).expect("written");
    drop(w);
    let folder = dereth_dat::overlay::OverlayDir::new(dir).expect("a folder");
    std::sync::Arc::new(
        RetailDatStore::open_dir(&dereth_dat::testing::dat_dir())
            .expect("the retail files")
            .with_overlay(&folder, None)
            .expect("the overlay lays over them"),
    )
}

/// The land source over `store`.
fn land_over(store: std::sync::Arc<RetailDatStore>) -> DatLandSource {
    let region = dereth_world_data::landblock::load_region(&store).expect("the region");
    DatLandSource::new(store, &region).expect("the land")
}

/// Behaviour: none (which rule a converted land's rooms follow is this client's guard on a
/// converted world's own lists, not a claim about the game)
///
/// **The game's own world holds its rooms as the game does, and so does a converted land from the
/// converter's revision 5, whose dungeon rooms list every room in their sight; one of revision 4
/// holds every room of a block that holds its rooms.**
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_rule_for_rooms_held_follows_the_lands_converter_revision() {
    let retail = land_over(retail_store());
    assert!(retail.land_holds_rooms_by_sight(), "the game's own world");
    retail.set_rooms_by_sight(true);
    assert!(retail.rooms_by_sight());

    let five = dereth_dat::testing::ScratchDir::new("rooms-rule-5").expect("scratch");
    let land = land_over(store_on_a_land_of_revision(five.path(), 5));
    assert!(land.land_holds_rooms_by_sight(), "a land of revision 5");
    land.set_rooms_by_sight(true);
    assert!(land.rooms_by_sight());

    let four = dereth_dat::testing::ScratchDir::new("rooms-rule-4").expect("scratch");
    let land = land_over(store_on_a_land_of_revision(four.path(), 4));
    assert!(!land.land_holds_rooms_by_sight(), "a land of revision 4");
    land.set_rooms_by_sight(true);
    assert!(
        !land.rooms_by_sight(),
        "asked for, but its land does not allow it"
    );
    assert!(
        land.rooms_to_hold(DRUDGE).is_none(),
        "every room of a block"
    );
}

/// Every body of the world with the cells it is registered in, and each cell's list: each body
/// once in each loaded cell it reaches and in no other.
fn assert_registered_where_it_reaches(ws: &WorldState, when: &str) -> usize {
    let c = ws.character.as_ref().expect("a body");
    let land = land_of(ws);
    let resolver = dereth_physics::cell::CellResolver::new(land.as_ref());
    let mut listed = std::collections::BTreeMap::<_, Vec<CellId>>::new();
    for (cell, bodies) in c.world.cell_shadows() {
        assert!(
            resolver.get_visible(cell).is_some(),
            "{when}: {cell:x?} is not loaded and lists bodies"
        );
        for h in bodies {
            listed.entry(*h).or_default().push(cell);
        }
    }
    let mut statics = 0;
    for (h, o) in c.world.objects() {
        if o.id.0 != 0 || !o.state.is_static() || h == c.handle {
            continue;
        }
        let mut reaches = dereth_physics::cell::CellArray::new();
        resolver.find_static_cell_list(
            &o.position,
            &o.geometry,
            (o.state.has_physics_bsp(), o.part_scale(), None),
            &mut reaches,
        );
        let mut want: Vec<CellId> = reaches
            .cells
            .iter()
            .filter(|c| c.cell.is_some())
            .map(|c| c.cell_id)
            .collect();
        want.sort_unstable();
        let mut got = listed.remove(&h).unwrap_or_default();
        got.sort_unstable();
        assert_eq!(
            got, want,
            "{when}: a static object of {:x?}",
            o.position.cell
        );
        statics += 1;
    }
    statics
}

/// Behaviour: world.landblock-detail.what-reaches-into-a-room-taken-in-later-is-solid-there
///
/// **Rooms let go and taken in again leave every static object registered once in each room it
/// reaches that is held, and in no other.** A walk through ten rooms of the dungeon
/// 0x7E02 and back, twice, past a rock that stands in several of them: after each step, every static object's rooms are those the game's
/// rule for static objects gives it among the rooms held now, and no room let go lists anything.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_static_object_is_registered_in_the_rooms_held_after_rounds_of_letting_go_and_taking_in() {
    // Each room beside the one before.
    const WAY: [u32; 11] = [
        0x7E02_0209,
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
    let store = retail_store();
    let cfg = SceneConfig {
        landblock: 0x7E02,
        character: true,
        start_cell: Some(CellId(WAY[0])),
        land_radius: 2,
        scenery_radius: 1,
        ..SceneConfig::default()
    };
    let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
    stand_at_start_cell(&mut ws, &store, &cfg);
    residency.stream(&mut ws, &store, &cfg);
    let land = land_of(&ws);
    let decoded = dereth_world_data::env_cells::EnvCellLoader::new().load_block(&store, 0x7E02);
    let let_go = land.rooms_let_go();
    let mut statics = assert_registered_where_it_reaches(&ws, "at the start");
    for round in 0..2 {
        for cell in WAY.iter().skip(1).chain(WAY.iter().rev().skip(1)) {
            let cell = CellId(*cell);
            step_into(&mut ws, &mut residency, &store, &cfg, &decoded, cell);
            let when = format!("round {round}, in {cell:x?}");
            statics = statics.max(assert_registered_where_it_reaches(&ws, &when));
        }
    }
    assert!(statics > 20, "{statics} static objects at most");
    assert!(land.rooms_let_go() > let_go + 10, "rooms were let go");
}
