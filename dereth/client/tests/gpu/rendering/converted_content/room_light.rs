//! A converted world's rooms in their own light (`CD-ac2-room-light`): a room the world's room light
//! names takes the color the record gives each of its vertices in place of the game's burn of the
//! nearest lights. The game's own rooms are the shared guard's ([`super`]).

use super::{converted_world, frame, light_of, moved, room_light_of, HIDEOUT};

/// Behaviour: rendering.lighting.a-worlds-room-light-lights-its-own-rooms
/// **A named room takes its own light.** In the Drudge Hideout lit as a converted dungeon (its
/// own dark ambient and the dimmer viewer light), a room light naming every room of it, each
/// vertex a dim gray, draws the entry room otherwise than the game's burn of its torches does;
/// and the walls' own light then follows the record, added to the ambient and the lights about
/// them: a brighter gray lights the same room brighter.
///
/// Oracle: the retail dats, a room light written for them; a GPU device.
#[test]
fn a_room_the_world_lights_takes_its_own_light_in_place_of_the_burn() {
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-room-light").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);

    let dungeon = (
        dereth_assets::ac2_content::DUNGEON_LIGHT,
        light_of(0x019E_0100, 0x019E_FFFD).encode(),
    );
    let burned = std::sync::Arc::new(converted_world(
        &scratch,
        "burned",
        std::slice::from_ref(&dungeon),
    ));
    let lit = |name: &str, gray: u8| {
        std::sync::Arc::new(converted_world(
            &scratch,
            name,
            &[
                dungeon.clone(),
                (
                    dereth_assets::ac2_content::ROOM_LIGHT,
                    room_light_of(0x019E_0100..0x019E_0200, [gray; 3]),
                ),
            ],
        ))
    };
    let (before, _) = frame(&burned, &mut gpu, HIDEOUT, true);
    let (dim, _) = frame(&lit("dim", 40), &mut gpu, HIDEOUT, true);
    let (bright, _) = frame(&lit("bright", 160), &mut gpu, HIDEOUT, true);
    let changed = moved(&before, &dim);
    eprintln!("room light: {changed} of {} bytes moved", before.len());
    assert!(
        changed > before.len() / 10,
        "the room's own light changed little: {changed}"
    );
    let mean = |f: &[u8]| f.iter().map(|&b| u64::from(b)).sum::<u64>() / f.len() as u64;
    assert!(
        mean(&bright) > mean(&dim) + 10,
        "a brighter record lit the room no brighter: {} against {}",
        mean(&bright),
        mean(&dim)
    );
}
