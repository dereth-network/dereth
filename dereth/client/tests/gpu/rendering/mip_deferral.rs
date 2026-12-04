//! A landscape whose compressed textures' mip chains are built off the main thread ends up exactly
//! the landscape that builds them in the upload.
//!
//! With a streaming budget the scene asks `dereth_scene::mip_worker` for each chain; a block whose
//! bake wanted one that was not ready is drawn meanwhile with that picture's one level, and baked
//! again once the chain is done. Streamed until nothing is left queued, it must hold the same blocks,
//! scenery, buildings, statics and triangles as the same window baked synchronously -- and the
//! deferral must actually have happened, or this proves nothing.
//! Fixture: the retail dats' Holtburg window (landblock 0xA9B4) on a software device.
//!
//! Behaviour: none (an equivalence of two bake paths inside the client, not a retail claim)

#![cfg(gpu)]

use std::sync::Arc;
use std::time::{Duration, Instant};
use {dereth_scene::world_scene::SceneReads, dereth_scene::world_scene::SceneWrites};

use dereth_client_runtime::present::Scene as _;
use dereth_dat::RetailDatStore;
use dereth_render::device::Gpu;
use {dereth_client_runtime::scene::SceneConfig, dereth_scene::world_scene::WorldScene};

fn store() -> Arc<RetailDatStore> {
    crate::common::dats()
}

fn device() -> Gpu {
    crate::common::test_gpu(320, 240)
}

fn config(budget: Option<Duration>) -> SceneConfig {
    // Holtburg and the blocks around it: a town's worth of buildings and statics.
    SceneConfig {
        landblock: 0xA9B4,
        land_radius: 2,
        scenery_radius: 1,
        character: false,
        stream_budget: budget,
        // Every object at full detail: which level a part draws at follows the camera, and the
        // two scenes pick their levels at different moments of the load.
        degrade_levels: false,
        part_degrades: false,
        ..SceneConfig::default()
    }
}

#[test]
fn a_landscape_baked_behind_the_mip_worker_matches_one_baked_in_place() {
    let store = store();
    // The deferred scene first, on a fresh device, so every chain it needs is genuinely cold.
    let mut gpu = device();
    let mut deferred = WorldScene::load(&store, &mut gpu, config(Some(Duration::from_millis(4))))
        .expect("the deferred scene loads");
    let deadline = Instant::now() + Duration::from_secs(120);
    while deferred.pending_slot_count() > 0 {
        assert!(
            Instant::now() < deadline,
            "the deferred scene never finished streaming"
        );
        deferred.stream(&store, &mut gpu).expect("streams");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        deferred.deferred_surfaces() > 0,
        "no bake waited on the worker, so this compared the synchronous path with itself"
    );
    let d = deferred.census();
    deferred.release_textures(&mut gpu);
    drop(deferred);

    let mut direct =
        WorldScene::load(&store, &mut gpu, config(None)).expect("the direct scene loads");
    assert_eq!(
        direct.pending_slot_count(),
        0,
        "an unbudgeted load builds everything at once"
    );
    assert_eq!(direct.deferred_surfaces(), 0, "and never defers");
    let s = direct.census();
    direct.release_textures(&mut gpu);

    assert_eq!(
        (
            d.blocks_meshed,
            d.scenery_objects,
            d.buildings,
            d.static_objects,
            d.object_triangles
        ),
        (
            s.blocks_meshed,
            s.scenery_objects,
            s.buildings,
            s.static_objects,
            s.object_triangles
        ),
        "deferred (blocks, scenery, buildings, statics, triangles) against direct"
    );
    assert!(
        s.scenery_objects + s.buildings + s.static_objects > 0,
        "the window has objects to compare"
    );
}

/// Whether the device holds a provisional texture: a picture's one level drawn while its chain
/// is built.
fn holds_provisional(gpu: &Gpu) -> bool {
    gpu.texture_keys()
        .iter()
        .any(|k| k.space() == dereth_render::TextureSpace::Provisional)
}

#[test]
fn a_block_whose_chains_are_still_built_is_drawn_at_once_and_takes_them_when_done() {
    let store = store();
    let mut gpu = device();
    // The viewer's block alone has objects, so it alone is what a load waits for.
    let viewer_only = |budget| SceneConfig {
        scenery_radius: 0,
        ..config(budget)
    };
    let mut streamed = WorldScene::load(
        &store,
        &mut gpu,
        viewer_only(Some(Duration::from_millis(4))),
    )
    .expect("the streamed scene loads");
    // Right after the load, the viewer's block is drawn with its objects, whatever chains are
    // still being built, and nothing near the viewer counts as loading for them.
    assert!(
        streamed.draw.provisional_surfaces() > 0 && holds_provisional(&gpu),
        "no picture waited on its chain, so this proves nothing"
    );
    // A bake reads and hands over each provisional picture once, however many of its surfaces
    // draw by it.
    assert!(
        streamed.draw.provisional_pictures() < streamed.draw.provisional_surfaces(),
        "provisional pictures read {} times for {} surfaces",
        streamed.draw.provisional_pictures(),
        streamed.draw.provisional_surfaces()
    );
    let first = streamed.census();
    assert!(
        first.scenery_objects + first.buildings + first.static_objects > 0,
        "the viewer's block is drawn with its objects while its chains are built"
    );
    assert!(
        !streamed.loading_near_viewer(),
        "a block drawn with provisional pictures is not one still loading"
    );
    let deadline = Instant::now() + Duration::from_secs(120);
    while streamed.pending_slot_count() > 0 {
        assert!(
            Instant::now() < deadline,
            "the streamed scene never finished"
        );
        streamed.stream(&store, &mut gpu).expect("streams");
        std::thread::sleep(Duration::from_millis(1));
    }
    // Every picture has its chain now: none is drawn by its provisional texture any more.
    assert!(
        !holds_provisional(&gpu),
        "a provisional texture outlived its chain"
    );
    assert_eq!(
        streamed.draw.stats.bake_unowned_releases, 0,
        "each provisional texture given back as often as it was taken"
    );
    let (s, digest) = (streamed.census(), streamed.draw.baked_objects_digest());
    streamed.release_textures(&mut gpu);
    drop(streamed);

    let mut direct =
        WorldScene::load(&store, &mut gpu, viewer_only(None)).expect("the direct scene loads");
    let (d, direct_digest) = (direct.census(), direct.draw.baked_objects_digest());
    direct.release_textures(&mut gpu);
    assert_eq!(
        (
            s.blocks_meshed,
            s.scenery_objects,
            s.buildings,
            s.static_objects,
            s.object_triangles
        ),
        (
            d.blocks_meshed,
            d.scenery_objects,
            d.buildings,
            d.static_objects,
            d.object_triangles
        ),
        "streamed (blocks, scenery, buildings, statics, triangles) against direct"
    );
    assert_eq!(
        digest, direct_digest,
        "the same batches, drawn the same way"
    );
}

/// One step of a scene: its update, and its streaming.
fn step(store: &RetailDatStore, scene: &mut WorldScene, gpu: &mut Gpu) {
    scene.update(
        dereth_client_runtime::camera::CameraInput::default(),
        dereth_client_runtime::character::CharacterInput::default(),
        dereth_primitives::LocalTime(0.0),
        0.0,
    );
    scene.stream(store, gpu).expect("streams");
}

/// Stream `scene` until nothing is queued, then a few frames more.
fn settle(store: &RetailDatStore, scene: &mut WorldScene, gpu: &mut Gpu) {
    // A guard against a hang, not a measure.
    let deadline = Instant::now() + Duration::from_secs(240);
    while scene.pending_slot_count() > 0 {
        assert!(Instant::now() < deadline, "the scene never finished");
        step(store, scene, gpu);
        std::thread::sleep(Duration::from_millis(1));
    }
    for _ in 0..3 {
        step(store, scene, gpu);
    }
}

/// What a settled scene holds and draws: its census's counts, its baked objects' digest, and
/// every byte of every level of their pictures on the device.
fn drawn(scene: &WorldScene, gpu: &mut Gpu) -> ((usize, usize, usize, usize, usize), u64, u64) {
    let c = scene.census();
    (
        (
            c.blocks_meshed,
            c.scenery_objects,
            c.buildings,
            c.static_objects,
            c.object_triangles,
        ),
        scene.draw.baked_objects_digest(),
        scene
            .draw
            .baked_pictures_digest(gpu)
            .expect("the pictures read back"),
    )
}

/// `Render.EnvironmentTextureDetail` at its default, full-size pictures.
const FULL_DETAIL: u32 = 1;
/// `Render.EnvironmentTextureDetail` at `Low`: pictures a quarter of the size each way.
const LOW_DETAIL: u32 = 3;
const FULL: u32 = dereth_render::texture::ImageScale::FullRes as u32;
const QUARTER: u32 = dereth_render::texture::ImageScale::QuarterRes as u32;

/// **A texture detail change lets the old scale's mip chains go; the new scale draws what a
/// session started at it draws, and the old scale come back to makes its chains again and draws
/// what it drew.** Holtburg streamed at full detail keeps full-size chains; at `Low` it keeps only
/// quarter-size ones and draws, picture byte for byte, what a scene loaded at `Low` draws; back at
/// full detail it keeps only full-size ones again, made anew, and draws what it drew before.
#[test]
fn a_texture_detail_change_lets_the_old_scales_chains_go_and_draws_as_a_fresh_session() {
    let store = store();
    let mut gpu = device();
    let budget = Some(Duration::from_millis(4));
    let mut scene = WorldScene::load(&store, &mut gpu, config(budget)).expect("the scene loads");
    settle(&store, &mut scene, &mut gpu);
    let at_full = scene.draw.kept_chains_by_scale();
    assert!(
        at_full.get(&FULL).copied().unwrap_or(0) > 0,
        "full detail keeps full-size chains: {at_full:?}"
    );
    let full_drawn = drawn(&scene, &mut gpu);

    scene.draw.cfg.render.environment_texture_detail = LOW_DETAIL;
    let work = scene
        .update_from_preferences(&store, &mut gpu)
        .expect("the detail applies");
    assert!(work.flushed, "the change flushed the world");
    settle(&store, &mut scene, &mut gpu);
    let at_low = scene.draw.kept_chains_by_scale();
    assert_eq!(
        at_low.get(&FULL),
        None,
        "no full-size chain kept after the change: {at_low:?}"
    );
    assert!(
        at_low.get(&QUARTER).copied().unwrap_or(0) > 0,
        "the quarter-size chains are kept: {at_low:?}"
    );
    let low_drawn = drawn(&scene, &mut gpu);

    let mut fresh = WorldScene::load(&store, &mut gpu, {
        let mut c = config(budget);
        c.render.environment_texture_detail = LOW_DETAIL;
        c
    })
    .expect("the fresh scene loads");
    settle(&store, &mut fresh, &mut gpu);
    let fresh_drawn = drawn(&fresh, &mut gpu);
    fresh.release_textures(&mut gpu);
    drop(fresh);
    assert_eq!(
        low_drawn, fresh_drawn,
        "at Low after the change (counts, objects, pictures) against a session started at Low"
    );

    scene.draw.cfg.render.environment_texture_detail = FULL_DETAIL;
    scene
        .update_from_preferences(&store, &mut gpu)
        .expect("the detail applies");
    settle(&store, &mut scene, &mut gpu);
    let back = scene.draw.kept_chains_by_scale();
    assert_eq!(
        back.get(&QUARTER),
        None,
        "no quarter-size chain kept once back: {back:?}"
    );
    assert_eq!(
        back.get(&FULL),
        at_full.get(&FULL),
        "back at full detail, its chains made again, as many as before: {back:?}"
    );
    assert_eq!(
        drawn(&scene, &mut gpu),
        full_drawn,
        "back at full detail (counts, objects, pictures) against before the change"
    );
    scene.release_textures(&mut gpu);
}
