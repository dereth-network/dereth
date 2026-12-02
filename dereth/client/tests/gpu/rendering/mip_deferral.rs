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
