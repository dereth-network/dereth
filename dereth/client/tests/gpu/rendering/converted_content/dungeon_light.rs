//! A converted world's dungeons in their own light (`CD-ac2-dungeon-light`): a dungeon the world's
//! dungeon light names is drawn in its own ambient and fog, and what stands in it is lit by its own
//! lights' falloff. The game's own dungeons are the shared guard's ([`super`]).

use super::{converted_world, frame, light_of, moved, store, HIDEOUT};

/// Behaviour: rendering.lighting.a-worlds-own-dungeon-lights-what-stands-in-it-by-its-own-falloff
/// **A named dungeon is drawn in its own light.** With a dungeon light naming the Drudge
/// Hideout's cells, the entry room, and the body standing in it, are drawn otherwise than the
/// plain hideout, and every one of its lights lights what stands in it by the dungeon's own
/// falloff: the control for the shared guard, which sees no change where nothing is named.
///
/// Oracle: the retail dats, a dungeon light written for them; a GPU device.
#[test]
fn a_dungeon_the_world_lights_is_drawn_in_its_own_light() {
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-dungeon-light").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let hideout = std::sync::Arc::new(converted_world(
        &scratch,
        "hideout",
        &[(
            dereth_assets::ac2_content::DUNGEON_LIGHT,
            light_of(0x019E_0100, 0x019E_FFFD).encode(),
        )],
    ));
    let (before, _) = frame(&plain, &mut gpu, HIDEOUT, true);
    let (after, falloffs) = frame(&hideout, &mut gpu, HIDEOUT, true);
    let changed = moved(&before, &after);
    eprintln!("dungeon light: {changed} of {} bytes moved", before.len());
    assert!(
        changed > before.len() / 10,
        "the hideout's own light changed little: {changed}"
    );
    assert!(!falloffs.is_empty());
    for f in falloffs {
        assert_eq!(
            (f[0], f[1]),
            (1.0, 0.0),
            "a light of the hideout lights what stands in it by the game's falloff: {f:?}"
        );
        assert!(f[2] > 0.0, "{f:?}");
    }
}
