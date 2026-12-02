//! A teleport to a place where the body cannot be put down: the training academy's first room
//! (`0x7F03_0100`), its feet 0.45 m under the floor at the room's middle. The room is found, but
//! no place the placement tries is clear, so it is refused. The body stays exactly there, in the
//! room and live, and walking east takes it out onto the floor of the next room.

use std::sync::Arc;

use dereth_client_runtime::character::Character;
use dereth_primitives::{CellId, Frame, LocalTime, Position, Quat, Vec3};

const ROOM: CellId = CellId(0x7F03_0100);
/// How far under the floor the feet are sent: deep enough that the lowest sphere is sunk into
/// the floor, shallow enough that its center is still in the room.
const SUNK: f32 = 0.45;

fn step(c: &mut Character, t: &mut f64, frames: u32) {
    for _ in 0..frames {
        *t += 1.0 / 30.0;
        c.update(LocalTime(*t));
    }
}

/// Behaviour: movement.teleport.a-refused-arrival-stays-where-it-was-put-and-walks-out
#[test]
fn a_refused_arrival_stays_where_it_was_put_and_walks_out() {
    let store = Arc::new(dereth_dat::testing::open_store_or_fail());
    let region = dereth_world_data::landblock::load_region(&store).expect("region");
    let mut c = Character::new(&store, &region, 0x7F03, (96.0, 96.0)).expect("real DAT body");
    c.land().load_block_cells(ROOM.landblock());
    let mut t = 0.0;

    // Premise: put down above the floor, the body lands and stands on it.
    c.teleport(Position::new(
        ROOM,
        Frame::new(Vec3::new(150.0, -230.0, -11.3), Quat::IDENTITY),
    ));
    step(&mut c, &mut t, 30);
    assert_eq!(c.stats.teleports_committed, 1);
    assert!(c.on_ground(), "the room's floor holds the body");
    let floor = c.position().frame.origin;

    // The refused arrival.
    let mut sunk = floor;
    sunk.z -= SUNK;
    let sent = Position::new(ROOM, Frame::new(sunk, Quat::IDENTITY));
    c.teleport(sent);
    assert_eq!(
        (c.stats.teleports_committed, c.stats.teleports_uncommitted),
        (1, 1),
        "premise: the placement is refused here"
    );
    assert_eq!(c.position(), sent, "the body is where it was sent");
    assert_eq!(
        c.world.get(c.handle).and_then(|o| o.cell),
        Some(ROOM),
        "and in the room, not out of the world"
    );

    // It stays there, standing.
    step(&mut c, &mut t, 30);
    let held = c.position().frame.origin;
    assert!(
        (held.x - sunk.x).abs() < 1e-3 && (held.y - sunk.y).abs() < 1e-3,
        "it stays where it was put: {held:?}"
    );
    assert!(c.in_contact() && c.on_ground(), "standing");

    // Walking takes it out onto the floor.
    c.face_heading(90.0);
    c.input.forward = true;
    step(&mut c, &mut t, 90);
    c.input.forward = false;
    step(&mut c, &mut t, 30);
    let end = c.position().frame.origin;
    let walked = ((end.x - sunk.x).powi(2) + (end.y - sunk.y).powi(2)).sqrt();
    assert!(walked > 5.0, "it walks out: {walked} m to {end:?}");
    assert!(c.on_ground(), "and stands");
    assert!(
        (end.z - floor.z).abs() < 0.1,
        "on the floor, not under it: {end:?} against {floor:?}"
    );
}
