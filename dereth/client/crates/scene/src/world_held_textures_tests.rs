//! Behaviour: none (the scene's own texture bookkeeping as the remaster's switch holds the world's pictures and gives them back)

use super::*;
use std::sync::Arc;

fn gpu() -> Gpu {
    Gpu::new(
        None,
        &dereth_render::device::DeviceConfig {
            width: 64,
            height: 64,
            ..Default::default()
        },
    )
    .expect("required headless WARP device")
}

/// `frames` of the frame's scene steps: the objects (which builds the emitters' meshes), the
/// update (which runs their scripts) and the streaming.
fn step(
    scene: &mut WorldScene,
    store: &Arc<RetailDatStore>,
    gpu: &mut Gpu,
    stream: &mut dereth_client_runtime::objects::ObjectStream,
    t: &mut f64,
    frames: usize,
) {
    for _ in 0..frames {
        *t += dereth_client_runtime::platform::clock::HEADLESS_STEP;
        scene
            .draw
            .sync_objects(&mut scene.world, store, gpu, stream)
            .expect("sync_objects");
        scene.draw.update(
            &mut scene.world,
            dereth_client_runtime::camera::CameraInput::default(),
            dereth_client_runtime::character::CharacterInput::default(),
            dereth_primitives::LocalTime(*t),
            1.0 / 30.0,
        );
        scene
            .draw
            .stream(&mut scene.world, store, gpu)
            .expect("stream");
    }
}

/// The emitters' particle meshes are built with the one held texel while the remaster draws the
/// world, and with their own pictures again once it stops: every mesh then binds a texture the
/// device holds under its picture's key, and nothing is given back twice. Holtburg's torches and
/// braziers are the emitters.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn particles_take_their_own_pictures_again_when_the_world_stops_holding_them() {
    let store =
        Arc::new(dereth_dat::testing::open_store().expect("required installed retail DATs"));
    let mut gpu = gpu();
    let mut scene = WorldScene::load(
        &store,
        &mut gpu,
        SceneConfig {
            landblock: 0xA9B4,
            land_radius: 1,
            scenery_radius: 1,
            character: false,
            particles: true,
            time_of_day: Some(0.5),
            ..Default::default()
        },
    )
    .expect("Holtburg loads");
    let mut stream = dereth_client_runtime::objects::ObjectStream::new();
    let mut t = 0.0;

    // The remaster draws the world: every textured surface takes the held texel.
    scene
        .draw
        .hold_world_textures(&mut scene.world, &store, &mut gpu, true)
        .expect("held");
    step(&mut scene, &store, &mut gpu, &mut stream, &mut t, 8);
    let texel = scene.draw.land.bake.held.expect("a held texel");
    let held = scene.draw.particle_gfx.textures();
    assert!(!held.is_empty(), "the torches' emitters have meshes");
    assert!(
        held.iter().all(|&s| s == texel),
        "the premise: while held, every particle mesh takes the texel"
    );

    // The remaster stops: the world's own pictures are made again.
    scene
        .draw
        .hold_world_textures(&mut scene.world, &store, &mut gpu, false)
        .expect("given back");
    step(&mut scene, &store, &mut gpu, &mut stream, &mut t, 8);
    let own = scene.draw.particle_gfx.textures();
    assert!(!own.is_empty(), "the emitters' meshes are built again");
    let keyed: std::collections::HashSet<u32> = gpu
        .texture_keys()
        .into_iter()
        .filter_map(|k| gpu.texture_slot_of(k))
        .map(|s| s.0)
        .collect();
    let unkeyed: Vec<_> = own.iter().filter(|s| !keyed.contains(&s.0)).collect();
    assert!(
        unkeyed.is_empty(),
        "every particle mesh binds its own picture, not the held texel: {} of {} do not",
        unkeyed.len(),
        own.len()
    );
    assert_eq!(
        scene.draw.land.bake.unowned_releases, 0,
        "nothing was given back twice"
    );
}
