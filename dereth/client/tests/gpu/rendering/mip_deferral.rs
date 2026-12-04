//! A landscape whose compressed textures' mip chains are built off the main thread ends up exactly
//! the landscape that builds them in the upload.
//!
//! With a streaming budget the scene asks `dereth_scene::mip_worker` for each chain; a block whose
//! bake wanted one that was not ready is drawn meanwhile with that picture's one level, and baked
//! again once the chain is done. Streamed until nothing is left queued, it must hold the same blocks,
//! scenery, buildings, statics and triangles as the same window baked synchronously -- and the
//! deferral must actually have happened, or this proves nothing.
//! Fixture: the retail dats' Holtburg window (landblock 0xA9B4) on a software device; for another
//! era's look, the February 2005 `portal.dat` (`DERETH_TEST_PRETOD_DAT_DIR`).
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

/// A census's blocks, scenery, buildings, statics and triangles; a digest of the baked objects;
/// and one of their pictures on the device.
type Drawn = ((usize, usize, usize, usize, usize), u64, u64);

/// What a settled scene holds and draws: its census's counts, its baked objects' digest, and
/// every byte of every level of their pictures on the device.
fn drawn(scene: &WorldScene, gpu: &mut Gpu) -> Drawn {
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

    // On a device of its own, so it shares no picture with the scene changed.
    let mut fresh_gpu = device();
    let mut fresh = WorldScene::load(&store, &mut fresh_gpu, {
        let mut c = config(budget);
        c.render.environment_texture_detail = LOW_DETAIL;
        c
    })
    .expect("the fresh scene loads");
    settle(&store, &mut fresh, &mut fresh_gpu);
    let fresh_drawn = drawn(&fresh, &mut fresh_gpu);
    fresh.release_textures(&mut fresh_gpu);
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

/// The end-of-retail world with the February 2005 `portal.dat` beside it for presentation, or a
/// failed test.
fn with_legacy_portal() -> Arc<RetailDatStore> {
    let legacy = dereth_dat::testing::classic_dat_dir().unwrap_or_else(|| {
        panic!("DERETH_TEST_PRETOD_DAT_DIR names no folder with the February 2005 portal.dat")
    });
    Arc::new(
        dereth_dat::testing::open_store_or_fail()
            .with_classic_portal(&legacy)
            .unwrap_or_else(|e| panic!("the February 2005 portal did not attach: {e}")),
    )
}

/// What a settled scene drawn with another era's look holds and draws: [`drawn`]'s, and every
/// byte of every level of its sky's pictures on the device.
fn drawn_with_sky(scene: &WorldScene, gpu: &mut Gpu) -> (Drawn, Option<u64>) {
    let objects = drawn(scene, gpu);
    let sky = scene
        .draw
        .sky_pictures_digest(gpu)
        .expect("the sky's pictures read back");
    (objects, sky)
}

/// **With the February 2005 look on the objects and the sky, a texture detail change applies to
/// them too: the look keeps no chain of the old scale, and the town and the sky draw what a
/// session started at the new detail draws; back at the old detail they draw what they drew.**
/// Holtburg with the older files' objects and sky, streamed at full detail, at `Low`, and back:
/// at `Low` no full-size chain is kept, and the counts, the baked objects and every byte of every
/// level of the objects' and the sky's pictures are those of a scene loaded at `Low`.
#[test]
fn a_texture_detail_change_applies_to_another_eras_look_and_sky() {
    let store = with_legacy_portal();
    let mut gpu = device();
    let legacy = |detail: u32| {
        let mut c = config(Some(Duration::from_millis(4)));
        c.render.objects = Some(dereth_client_runtime::render_prefs::RegionStyle::LegacyHardware);
        c.render.sky = Some(dereth_client_runtime::render_prefs::RegionStyle::LegacyHardware);
        c.render.environment_texture_detail = detail;
        c
    };
    let mut scene =
        WorldScene::load(&store, &mut gpu, legacy(FULL_DETAIL)).expect("the scene loads");
    settle(&store, &mut scene, &mut gpu);
    assert!(
        scene.draw.baked_batches_from_look() > 0,
        "no block's objects are drawn with the older look, so this proves nothing"
    );
    let at_full = scene.draw.kept_chains_by_scale();
    let full_drawn = drawn_with_sky(&scene, &mut gpu);
    assert!(full_drawn.1.is_some(), "a sky is drawn");

    scene.draw.cfg.render.environment_texture_detail = LOW_DETAIL;
    scene
        .update_from_preferences(&store, &mut gpu)
        .expect("the detail applies");
    settle(&store, &mut scene, &mut gpu);
    let at_low = scene.draw.kept_chains_by_scale();
    assert_eq!(
        at_low.get(&FULL),
        None,
        "no full-size chain kept after the change, the look's among them: {at_low:?}"
    );
    let low_drawn = drawn_with_sky(&scene, &mut gpu);

    // On a device of its own, so it shares no picture with the scene changed.
    let mut fresh_gpu = device();
    let mut fresh = WorldScene::load(&store, &mut fresh_gpu, legacy(LOW_DETAIL))
        .expect("the fresh scene loads");
    settle(&store, &mut fresh, &mut fresh_gpu);
    let fresh_drawn = drawn_with_sky(&fresh, &mut fresh_gpu);
    fresh.release_textures(&mut fresh_gpu);
    drop(fresh);
    assert_eq!(
        low_drawn, fresh_drawn,
        "at Low after the change (counts, objects, pictures, sky) against a session started at Low"
    );

    scene.draw.cfg.render.environment_texture_detail = FULL_DETAIL;
    scene
        .update_from_preferences(&store, &mut gpu)
        .expect("the detail applies");
    settle(&store, &mut scene, &mut gpu);
    assert_eq!(
        scene.draw.kept_chains_by_scale(),
        at_full,
        "back at full detail, the chains kept are those kept before"
    );
    assert_eq!(
        drawn_with_sky(&scene, &mut gpu),
        full_drawn,
        "back at full detail (counts, objects, pictures, sky) against before the change"
    );
    scene.release_textures(&mut gpu);
}

/// `Render.EnvironmentTextureDetail` at its highest, `Very High`: a picture with a
/// high-resolution level is loaded at it where the high-resolution file is granted.
const HIGHEST_DETAIL: u32 = 0;

/// The end-of-retail files with the high-resolution file granted, as the server's interrogation
/// grants it, on a store of the test's own.
fn granted() -> Arc<RetailDatStore> {
    let store = dereth_dat::testing::open_store_or_fail();
    assert!(
        store.grant_highres().expect("client_highres.dat opens"),
        "the retail install holds client_highres.dat"
    );
    Arc::new(store)
}

/// The pictures on the device that are a high-resolution level, by their keys.
fn high_res_pictures(store: &RetailDatStore, gpu: &Gpu) -> std::collections::BTreeSet<u64> {
    let highres = store.highres().expect("granted");
    gpu.texture_keys()
        .into_iter()
        .filter(|k| k.space() == dereth_render::TextureSpace::World)
        .map(dereth_render::TextureKey::raw)
        .filter(|raw| {
            // LINT-OK: a world picture's key holds its level's id in its low half.
            #[allow(clippy::cast_possible_truncation)]
            let id = *raw as u32;
            highres.contains(dereth_primitives::DataId(id))
        })
        .collect()
}

/// Move the viewer `blocks` blocks east and stream until the window round it is built.
fn walk_east(store: &RetailDatStore, scene: &mut WorldScene, gpu: &mut Gpu, blocks: f32) {
    scene.camera.position.x += blocks * dereth_terrain::consts::BLOCK_LENGTH;
    step(store, scene, gpu);
    settle(store, scene, gpu);
}

/// What a fresh session draws round `block` at `detail`, with the high-resolution file granted,
/// on a device of its own.
fn fresh_at(block: (i32, i32), detail: u32) -> Drawn {
    use dereth_terrain::consts::BLOCK_LENGTH;
    let store = granted();
    let mut gpu = device();
    let landblock = u16::try_from((block.0 << 8) | block.1).expect("a landblock");
    let mut cfg = SceneConfig {
        landblock,
        ..config(Some(Duration::from_millis(4)))
    };
    cfg.render.environment_texture_detail = detail;
    let mut scene = WorldScene::load(&store, &mut gpu, cfg).expect("the fresh scene loads");
    scene.camera.position.x = BLOCK_LENGTH * 0.5;
    scene.camera.position.y = BLOCK_LENGTH * 0.5;
    step(&store, &mut scene, &mut gpu);
    settle(&store, &mut scene, &mut gpu);
    assert_eq!(scene.viewer_block(), Some(block));
    let seen = drawn(&scene, &mut gpu);
    scene.release_textures(&mut gpu);
    seen
}

/// **A texture detail change picks the level of the pictures loaded after it; a picture drawn
/// when it comes keeps its level.** With the high-resolution file granted, Holtburg is streamed at
/// the default detail, then set to `Very High`: the pictures drawn stay as they were, no
/// high-resolution picture among them. Ten blocks east, the window loaded after the change draws
/// its high-resolution pictures, what a session started there at `Very High` draws. Set back to
/// the default, the high-resolution pictures drawn stay; ten blocks further, the window loaded
/// after draws none, what a session started there at the default draws.
#[test]
fn a_texture_detail_change_picks_the_level_of_the_pictures_loaded_after_it() {
    use dereth_terrain::consts::BLOCK_LENGTH;
    let store = granted();
    let mut gpu = device();
    let mut scene = WorldScene::load(&store, &mut gpu, {
        let mut c = config(Some(Duration::from_millis(4)));
        c.render.environment_texture_detail = FULL_DETAIL;
        c
    })
    .expect("the scene loads");
    scene.camera.position.x = BLOCK_LENGTH * 0.5;
    scene.camera.position.y = BLOCK_LENGTH * 0.5;
    step(&store, &mut scene, &mut gpu);
    settle(&store, &mut scene, &mut gpu);
    assert!(
        high_res_pictures(&store, &gpu).is_empty(),
        "the default detail loads no high-resolution picture"
    );

    scene.draw.cfg.render.environment_texture_detail = HIGHEST_DETAIL;
    scene
        .update_from_preferences(&store, &mut gpu)
        .expect("the detail applies");
    settle(&store, &mut scene, &mut gpu);
    assert!(
        high_res_pictures(&store, &gpu).is_empty(),
        "the pictures drawn at the change keep their level"
    );

    walk_east(&store, &mut scene, &mut gpu, 10.0);
    let east = scene.viewer_block().expect("a viewer block");
    let loaded_after = high_res_pictures(&store, &gpu);
    eprintln!(
        "{} high-resolution pictures loaded after the change to Very High",
        loaded_after.len()
    );
    assert!(
        !loaded_after.is_empty(),
        "the window loaded after the change draws high-resolution pictures"
    );
    assert_eq!(
        drawn(&scene, &mut gpu),
        fresh_at(east, HIGHEST_DETAIL),
        "the window loaded after the change (counts, objects, pictures) against a session \
         started there at Very High"
    );

    scene.draw.cfg.render.environment_texture_detail = FULL_DETAIL;
    scene
        .update_from_preferences(&store, &mut gpu)
        .expect("the detail applies");
    settle(&store, &mut scene, &mut gpu);
    assert_eq!(
        high_res_pictures(&store, &gpu),
        loaded_after,
        "the high-resolution pictures drawn at the change back keep their level"
    );

    walk_east(&store, &mut scene, &mut gpu, 10.0);
    let further = scene.viewer_block().expect("a viewer block");
    assert!(
        high_res_pictures(&store, &gpu).is_empty(),
        "the window loaded after the change back draws no high-resolution picture"
    );
    assert_eq!(
        drawn(&scene, &mut gpu),
        fresh_at(further, FULL_DETAIL),
        "the window loaded after the change back (counts, objects, pictures) against a session \
         started there at the default detail"
    );
    assert_eq!(
        scene.draw.stats.bake_unowned_releases, 0,
        "every picture given back as often as it was taken"
    );
    scene.release_textures(&mut gpu);
}
