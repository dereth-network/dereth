//! Where the land's ambient sounds are heard: outdoors and in a room that sees outside, and not in
//! one that does not. Fixture: the retail dats' Holtburg (landblock 0xA9B4), the first room of one
//! of its houses, and the Holtburg Redoubt's hall (0x0163), a body built with no device.

use dereth_physics::LandSource as _;
use dereth_primitives::{CellId, Frame, Position, Quat};

use super::rooms_held::{bring_up, HALL};

/// A room of a house in Holtburg, whose door and windows look outside.
const HOUSE: CellId = CellId(0xA9B4_0100);

/// Behaviour: audio.ambient.the-lands-sounds-go-on-in-a-room-that-sees-outside
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_lands_sounds_are_heard_outdoors_and_in_a_room_that_sees_outside() {
    let (mut app, _shell) = bring_up(true);
    let ws = app.world.as_mut().expect("a world");
    let hall = CellId(HALL);
    let outdoors = ws.viewer_cell_id().expect("a body");
    assert!(dereth_physics::landdefs::is_outdoors(outdoors));
    ws.character
        .as_ref()
        .expect("a body")
        .land()
        .load_block_cells(hall.landblock());
    let sees_outside = |ws: &crate::world_state::WorldState, cell| {
        let land = ws.character.as_ref().expect("a body").land();
        land.env_cell(cell).expect("the room is held").seen_outside
    };
    assert!(sees_outside(ws, HOUSE) && !sees_outside(ws, hall));

    for (cell, heard) in [(outdoors, true), (HOUSE, true), (hall, false)] {
        if cell != outdoors {
            let at = ws.standable_point(cell).expect("a place to stand");
            let body = ws.character.as_mut().expect("a body");
            body.set_position_simple(Position::new(cell, Frame::new(at, Quat::IDENTITY)));
        }
        assert_eq!(ws.viewer_cell_id(), Some(cell));
        // Wherever the camera is, in the same place as the player or not.
        for camera in [outdoors, HOUSE, hall] {
            ws.character.as_mut().expect("a body").camera.viewer_cell = Some(camera);
            assert_eq!(
                ws.hears_the_land(),
                heard,
                "the player in {cell:?}, the camera in {camera:?}"
            );
        }
    }
}
