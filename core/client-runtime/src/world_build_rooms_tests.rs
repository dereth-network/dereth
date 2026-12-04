//! The rooms the body's physics holds are the rooms the window draws: the rooms of the nearest
//! blocks, the ones it grows objects for, and the player's own room and the rooms it sees wherever
//! its block is. Counted at Holtburg and at a town with many rooms, on a walk that brings a block
//! into the nearest ones, off a dungeon whose window has walked off its block, and for a position
//! naming a room two blocks out.
//! Fixture: the retail dats (Holtburg 0xA9B4, 0x7D64, the training academy 0x8602), a body built
//! with no device.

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
/// **A block coming into the nearest blocks holds its rooms from the step that builds it, with
/// its drawing, and the body is a block away from them then.** Walking south from Holtburg into
/// 0xA9B3 brings 0xA9B2, two buildings and 27 rooms, into the nearest blocks: before the walk none
/// of its rooms is solid, after it every one is, and the body, just over the block line, stands
/// at least 100 m from every one of them.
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
    assert_eq!(solid.len(), 27, "0xA9B2's rooms are solid once it is built");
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
    assert_eq!(
        solid_rooms(&land, ACADEMY),
        room_and_what_it_sees(&store, other.id),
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
            stream.publish_physics_cells(&c.world);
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
