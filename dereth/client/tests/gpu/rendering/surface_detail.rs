//! A world's own surface detail (`CD-ac2-surface-detail`): a surface the world's overlay names in
//! its surface detail is detailed by its own picture, laid on by a signed add, in place of its
//! class's detail, under Environment Detail Textures; every other surface, and every surface of a
//! world without the record, as every retail world is, is drawn exactly as before. Fixture: the
//! Holtburg yard from the retail dats, still (no body, a pinned day), its buildings and the rooms
//! seen through their openings, on a headless device; overlays holding the record written to a
//! scratch folder.

#![cfg(gpu)]

use dereth_assets::surface_detail::{DetailBlend, SurfaceDetail, SurfaceDetailEntry};
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::DataId;
use dereth_render::device::Gpu;
use dereth_scene::world_scene::WorldScene;
use {dereth_scene::world_scene::SceneReads as _, dereth_scene::world_scene::SceneWrites as _};

const HOLTBURG: u16 = 0xA9B4;
/// Colier Mine's entrance room: a dungeon's environment cells, seen from inside one.
const MINE: u32 = 0x01AE_032C;
const DETAILED_WORLD: &str = "a world with surface detail";

fn store() -> RetailDatStore {
    crate::common::dat_store()
}

/// The retail world with an overlay holding `detail` as its surface detail, in `scratch`.
fn detailed_world(
    scratch: &dereth_dat::testing::ScratchDir,
    name: &str,
    detail: &SurfaceDetail,
) -> RetailDatStore {
    use dereth_dat::overlay::{OverlayDir, OverlayWriter};
    let dir = OverlayDir::new(&scratch.path().join(name)).expect("an overlay folder");
    let plain = store();
    let portal = plain.portal().base();
    let revision = dereth_dat::decompose::revision_over(&portal);
    let mut w = OverlayWriter::open_or_create(
        &dir.container(dereth_dat::ModernDat::Portal),
        &portal,
        "client_portal.dat",
        DETAILED_WORLD,
        1,
    )
    .expect("the portal overlay");
    w.save(
        &portal,
        dereth_assets::surface_detail::SURFACE_DETAIL,
        &detail.encode(),
        1,
        revision,
        1,
    )
    .expect("the surface detail saved");
    w.add_iteration(revision, 1).expect("the revision");
    w.flush(1).expect("flushed");
    drop(w);
    store()
        .with_overlay(&dir, Some(DETAILED_WORLD))
        .expect("the overlay over the world")
}

/// A surface detail naming every surface of the retail portal file's first 64 K surface ids, each
/// detailed by `texture` at tiling 10: Holtburg's buildings' and rooms' surfaces among them.
fn every_surface(texture: u32) -> SurfaceDetail {
    SurfaceDetail {
        entries: (0x0800_0000u32..0x0801_0000)
            .map(|s| SurfaceDetailEntry {
                surface: DataId(s),
                texture: DataId(texture),
                tiling: [10.0, 10.0],
                blend: DetailBlend::SignedAdd,
            })
            .collect(),
    }
}

/// One still frame of Holtburg drawn from `store`, with Environment Detail Textures `on`.
fn frame(store: &std::sync::Arc<RetailDatStore>, gpu: &mut Gpu, on: bool) -> Vec<u8> {
    frame_in(store, gpu, on, None)
}

/// One still frame drawn from `store` with Environment Detail Textures `on`: Holtburg, or, with
/// `cell`, from inside that dungeon cell.
fn frame_in(
    store: &std::sync::Arc<RetailDatStore>,
    gpu: &mut Gpu,
    on: bool,
    cell: Option<u32>,
) -> Vec<u8> {
    let base = SceneConfig::default();
    #[allow(clippy::cast_possible_truncation)] // a cell id's top 16 bits are its landblock
    let cfg = SceneConfig {
        landblock: cell.map_or(HOLTBURG, |c| (c >> 16) as u16),
        start_cell: cell.map(dereth_primitives::CellId),
        land_radius: 1,
        scenery_radius: 1,
        // The body stands the camera in the dungeon's cell; in Holtburg it would idle.
        character: cell.is_some(),
        particles: false,
        time_of_day: Some(0.5),
        game_time: Some(0.0),
        render: dereth_client_runtime::render_prefs::RenderPreferences {
            environment_detail_textures: on,
            ..base.render
        },
        ..base
    };
    let mut scene = WorldScene::load(store, gpu, cfg).expect("the scene loads");
    if cell.is_some() {
        let region = dereth_world_data::landblock::load_region(store).expect("the region decodes");
        scene
            .attach_character(store, &region, gpu)
            .expect("the body is created");
    }
    scene.reserve_upload_arena(gpu).expect("reserve the arena");
    gpu.begin_frame().expect("begin");
    scene.draw(gpu).expect("draw");
    gpu.end_frame().expect("end");
    gpu.capture().expect("capture").to_rgba()
}

fn moved(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len(), "the frames are the same size");
    a.iter().zip(b).filter(|(x, y)| x != y).count()
}

/// Behaviour: rendering.detail-textures.a-world-without-surface-detail-details-its-surfaces-as-the-game
/// **Retail is untouched.** Holtburg's buildings, and Colier Mine's rooms from inside one, with the
/// environment detail on, draw byte for byte the same with no surface detail and with one naming
/// no surface there: the per-surface path leaves every surface it does not name to its class's
/// detail, as before. Two plain runs of each first, so "the same" is a measurement, and the
/// class's detail moves pixels in each, so the detail is drawn there.
///
/// Oracle: the retail dats; a GPU device.
#[test]
fn a_world_without_surface_detail_draws_its_detail_exactly_as_before() {
    let scratch = dereth_dat::testing::ScratchDir::new("surface-detail-none").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let a = frame(&plain, &mut gpu, true);
    let b = frame(&plain, &mut gpu, true);
    assert_eq!(
        moved(&a, &b),
        0,
        "two plain runs already differ, so this cannot see"
    );
    let elsewhere = SurfaceDetail {
        entries: vec![SurfaceDetailEntry {
            surface: DataId(0x08FF_FF01),
            texture: DataId(0x0500_1786),
            tiling: [10.0, 10.0],
            blend: DetailBlend::SignedAdd,
        }],
    };
    let world = std::sync::Arc::new(detailed_world(&scratch, "elsewhere", &elsewhere));
    let c = frame(&world, &mut gpu, true);
    assert_eq!(
        moved(&a, &c),
        0,
        "a surface detail naming no surface here moved pixels"
    );
    let mine =
        |s: &std::sync::Arc<RetailDatStore>, gpu: &mut Gpu, on| frame_in(s, gpu, on, Some(MINE));
    let (m1, m2, m_off) = (
        mine(&plain, &mut gpu, true),
        mine(&plain, &mut gpu, true),
        mine(&plain, &mut gpu, false),
    );
    assert_eq!(
        moved(&m1, &m2),
        0,
        "two plain runs in the mine already differ"
    );
    assert!(
        moved(&m1, &m_off) > 0,
        "the mine's rooms draw no detail to compare"
    );
    assert_eq!(
        moved(&m1, &mine(&world, &mut gpu, true)),
        0,
        "a surface detail naming no surface here moved the mine's pixels"
    );
}

/// Behaviour: rendering.detail-textures.a-worlds-surface-detail-details-its-own-surfaces
/// **A named surface takes its own detail, under the same option.** With a surface detail naming
/// Holtburg's surfaces, each detailed by another picture than its class's and laid on by a signed
/// add, the environment detail moves Holtburg's pixels away from the frame its class's detail
/// draws; with the option off, the frame is the plain one byte for byte: no detail at all.
///
/// Oracle: the retail dats, a surface detail written for them; a GPU device.
#[test]
fn a_surface_the_world_details_takes_its_own_picture_only_with_the_option_on() {
    let scratch = dereth_dat::testing::ScratchDir::new("surface-detail").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let class_on = frame(&plain, &mut gpu, true);
    let off = frame(&plain, &mut gpu, false);
    assert!(
        moved(&class_on, &off) > 0,
        "the class's detail moves nothing here, so this cannot see"
    );
    // The landscape class's picture, which no building or room is detailed by.
    let world = std::sync::Arc::new(detailed_world(
        &scratch,
        "every",
        &every_surface(0x0500_1786),
    ));
    let own_on = frame(&world, &mut gpu, true);
    let own_off = frame(&world, &mut gpu, false);
    let changed = moved(&class_on, &own_on);
    eprintln!(
        "surface detail: {changed} of {} bytes moved from the class's detail",
        class_on.len()
    );
    assert!(
        changed > 0,
        "the surfaces' own detail drew nothing of its own"
    );
    assert_eq!(
        moved(&off, &own_off),
        0,
        "with the option off, a surface's own detail was still drawn"
    );
}
