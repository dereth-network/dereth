//! A converted world's dungeon without a fog of its own is drawn in none (`CD-ac2-dungeon-light`),
//! at any hour, where the game draws the hour's fog; the game's own dungeons and its land keep the
//! hour's fog.

use dereth_client_runtime::character::CharacterInput;
use dereth_client_runtime::scene::SceneConfig;
use dereth_primitives::{CellId, LandblockId, LocalTime, Position};
use dereth_scene::world_scene::WorldScene;
use {dereth_scene::world_scene::SceneReads as _, dereth_scene::world_scene::SceneWrites as _};

use super::{converted_world, light_of, store, Place, HIDEOUT, HOLTBURG, MINE};

/// The fog `store`'s scene installs at `place` at day fraction `hour`, after a second of frames
/// with the body standing there (in a dungeon), or one frame of the Holtburg yard.
fn fog_at(
    store: &std::sync::Arc<dereth_dat::RetailDatStore>,
    gpu: &mut dereth_render::device::Gpu,
    place: Place,
    hour: f32,
) -> dereth_render::camera::FogParams {
    let spot = match place {
        Place::Dungeon(cell, at) => Some((cell, at)),
        Place::Holtburg => None,
    };
    let base = SceneConfig::default();
    #[allow(clippy::cast_possible_truncation)] // a cell id's top 16 bits are its landblock
    let cfg = SceneConfig {
        landblock: spot.map_or(HOLTBURG, |(c, _)| (c >> 16) as u16),
        start_cell: spot.map(|(c, _)| CellId(c)),
        land_radius: 1,
        scenery_radius: 1,
        character: spot.is_some(),
        particles: false,
        time_of_day: Some(hour),
        game_time: Some(0.0),
        ..base
    };
    let mut scene = WorldScene::load(store, gpu, cfg).expect("the scene loads");
    let frames = if let Some((cell, at)) = spot {
        let region = dereth_world_data::landblock::load_region(store).expect("the region decodes");
        scene
            .attach_character(store, &region, gpu)
            .expect("the body is created");
        let c = scene.character.as_mut().expect("a body");
        #[allow(clippy::cast_possible_truncation)] // a cell id's top 16 bits are its landblock
        c.land().load_block_cells(LandblockId((cell >> 16) as u16));
        if let Some(at) = at {
            c.teleport(Position::new(CellId(cell), at));
        }
        30
    } else {
        1
    };
    let mut now = 0.0f64;
    for _ in 0..frames {
        if spot.is_some() {
            now += dereth_client_runtime::platform::clock::HEADLESS_STEP;
            scene.update(
                dereth_client_runtime::camera::CameraInput::default(),
                CharacterInput::default(),
                LocalTime(now),
                1.0 / 30.0,
            );
            dereth_client_runtime::camera::update_viewer(
                &mut scene,
                dereth_client_runtime::camera::CameraInput::default(),
                LocalTime(now),
                dereth_client_runtime::platform::clock::HEADLESS_STEP,
            );
            scene.stream(store, gpu).expect("stream");
        }
        scene.reserve_upload_arena(gpu).expect("reserve the arena");
        gpu.begin_frame().expect("begin");
        scene.draw(gpu).expect("draw");
        gpu.end_frame().expect("end");
    }
    let fog = scene.world_fog_state();
    scene.release_textures(gpu);
    fog
}

/// Behaviour: rendering.lighting.a-worlds-dungeon-light-lights-its-own-dungeons
/// **A named dungeon with no fog of its own draws none, at any hour; the game's places keep the
/// hour's.** With a dungeon light naming the Drudge Hideout's cells and no fog for them, the
/// hideout draws no fog at midnight, dawn, noon or dusk, where the plain hideout draws the hour's;
/// in the same world, Colier Mine (named by nothing) and the Holtburg yard draw exactly the fog the
/// plain world draws them at each hour.
///
/// Oracle: the retail dats, a dungeon light written for them; a GPU device.
#[test]
fn a_named_dungeon_without_a_fog_of_its_own_draws_none_at_any_hour() {
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-dungeon-fog").expect("scratch");
    let mut gpu = crate::common::test_gpu(160, 120);
    let plain = std::sync::Arc::new(store());
    let world = std::sync::Arc::new(converted_world(
        &scratch,
        "hideout",
        &[(
            dereth_assets::ac2_content::DUNGEON_LIGHT,
            light_of(0x019E_0100, 0x019E_FFFD).encode(),
        )],
    ));
    for hour in [0.0, 0.25, 0.5, 0.75] {
        let named = fog_at(&world, &mut gpu, HIDEOUT, hour);
        let game = fog_at(&plain, &mut gpu, HIDEOUT, hour);
        eprintln!("at {hour}: the named hideout {named:?}, the plain hideout {game:?}");
        assert!(
            !named.enabled,
            "the named hideout draws fog at {hour}: {named:?}"
        );
        assert!(
            game.enabled,
            "the plain hideout draws no fog at {hour}: {game:?}"
        );
        for place in [MINE, Place::Holtburg] {
            let (ours, theirs) = (
                fog_at(&world, &mut gpu, place, hour),
                fog_at(&plain, &mut gpu, place, hour),
            );
            assert_eq!(ours, theirs, "the game's own place at {hour}");
        }
    }
}
