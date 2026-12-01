//! A world's own dungeon light (`CD-ac2-dungeon-light`) leaves every other place as the game
//! draws it: a retail dungeon, its rooms, its lights and what stands in them, seen from inside
//! behind the player's body, and a retail town, draw byte for byte the same with no dungeon light
//! and with one naming no cell there; a dungeon the light names is drawn in its own. Fixture:
//! the Drudge Hideout's entry room and the Holtburg yard from the retail dats, still (a pinned day), on
//! a headless device; overlays holding the record written to a scratch folder.

#![cfg(gpu)]

use dereth_assets::dungeon_light::{DungeonLight, DungeonLook};
use dereth_client_runtime::character::CharacterInput;
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::{CellId, Frame, LandblockId, LocalTime, Position, Quat, Vec3};
use dereth_render::device::Gpu;
use dereth_scene::world_scene::WorldScene;
use {dereth_scene::world_scene::SceneReads as _, dereth_scene::world_scene::SceneWrites as _};

const HOLTBURG: u16 = 0xA9B4;
/// The Drudge Hideout's entry room, from a spot facing its cage doors: a dungeon's cells, lights
/// and what stands in them, seen from inside.
const HIDEOUT: (u32, Option<Frame>) = (
    0x019E_0114,
    Some(Frame::new(
        Vec3::new(8.117_457, -41.239_388, 0.005),
        Quat::new(0.932_085, 0.0, 0.0, -0.362_241),
    )),
);
/// A Holtburg training academy room, the body standing where the room puts it, near enough its
/// torches that they light it.
const ACADEMY: (u32, Option<Frame>) = (0x8602_01AD, None);
const LIT_WORLD: &str = "a world with dungeon light";

fn store() -> RetailDatStore {
    crate::common::dat_store()
}

/// The retail world with an overlay holding `light` as its dungeon light, in `scratch`.
fn lit_world(
    scratch: &dereth_dat::testing::ScratchDir,
    name: &str,
    light: &DungeonLight,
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
        LIT_WORLD,
        1,
    )
    .expect("the portal overlay");
    w.save(
        &portal,
        dereth_assets::dungeon_light::DUNGEON_LIGHT,
        &light.encode(),
        1,
        revision,
        1,
    )
    .expect("the dungeon light saved");
    w.add_iteration(revision, 1).expect("the revision");
    w.flush(1).expect("flushed");
    drop(w);
    store()
        .with_overlay(&dir, Some(LIT_WORLD))
        .expect("the overlay over the world")
}

/// A dungeon light for the cells `first..=last`, dark blue, without a fog.
fn light_of(first: u32, last: u32) -> DungeonLight {
    DungeonLight {
        dungeons: vec![DungeonLook {
            first,
            last,
            ambient: [0.02, 0.02, 0.08],
            fog: None,
        }],
    }
}

/// One frame drawn from `store`: the Holtburg yard, still, or, with `spot`, the player's body
/// standing there in a dungeon and the camera behind it, after a second of frames. With it, the
/// attenuation each static light in the pool lights what stands near it by.
fn frame(
    store: &std::sync::Arc<RetailDatStore>,
    gpu: &mut Gpu,
    spot: Option<(u32, Option<Frame>)>,
) -> (Vec<u8>, Vec<[f32; 3]>) {
    let base = SceneConfig::default();
    #[allow(clippy::cast_possible_truncation)] // a cell id's top 16 bits are its landblock
    let cfg = SceneConfig {
        landblock: spot.map_or(HOLTBURG, |(c, _)| (c >> 16) as u16),
        start_cell: spot.map(|(c, _)| CellId(c)),
        land_radius: 1,
        scenery_radius: 1,
        character: spot.is_some(),
        particles: false,
        time_of_day: Some(0.5),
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
    let mut rgba = Vec::new();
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
        rgba = gpu.capture().expect("capture").to_rgba();
    }
    assert!(
        spot.is_none()
            || scene
                .viewer_cell_id()
                .is_some_and(|c| c.0 & 0xFFFF >= 0x100),
        "the camera is not inside the dungeon: {:?}",
        scene.viewer_cell_id()
    );
    assert!(
        spot.is_none() || !scene.light_pools().statics.is_empty(),
        "no dungeon light reaches the body here"
    );
    let falloffs = scene
        .light_pools()
        .statics
        .iter()
        .map(|l| l.d3d.attenuation)
        .collect();
    scene.release_textures(gpu);
    (rgba, falloffs)
}

fn moved(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len(), "the frames are the same size");
    a.iter().zip(b).filter(|(x, y)| x != y).count()
}

/// Behaviour: rendering.lighting.a-dungeon-the-world-names-no-light-for-is-lit-as-the-games
/// **Retail is untouched.** the Drudge Hideout's entry room and a
/// training academy room, their walls, their lights and the player's body standing among them, and the Holtburg yard draw byte for byte the same with no dungeon light
/// and with one naming only cells of another block. Two plain runs of each first, so "the same"
/// is a measurement.
///
/// Oracle: the retail dats; a GPU device.
#[test]
fn a_retail_dungeon_and_town_draw_exactly_as_before_whatever_another_dungeon_is_lit_by() {
    let scratch = dereth_dat::testing::ScratchDir::new("dungeon-light-none").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let elsewhere = std::sync::Arc::new(lit_world(
        &scratch,
        "elsewhere",
        &light_of(0x0123_0100, 0x0123_01FF),
    ));
    for (place, cell) in [
        ("the Drudge Hideout", Some(HIDEOUT)),
        ("the academy", Some(ACADEMY)),
        ("Holtburg", None),
    ] {
        let (a, falloffs) = frame(&plain, &mut gpu, cell);
        let (b, _) = frame(&plain, &mut gpu, cell);
        assert_eq!(moved(&a, &b), 0, "two plain runs in {place} already differ");
        let lit = a
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 8 || p[1] > 8 || p[2] > 8)
            .count();
        assert!(
            lit > 1000,
            "{place} draws next to nothing to compare: {lit} lit pixels"
        );
        let (c, falloffs_elsewhere) = frame(&elsewhere, &mut gpu, cell);
        assert_eq!(
            moved(&a, &c),
            0,
            "a dungeon light naming no cell in {place} moved its pixels"
        );
        // The game's torches are bright enough to light what stands near them white either way,
        // so the pixels alone cannot show how; the lights the pool hands it can.
        for f in falloffs.iter().chain(&falloffs_elsewhere) {
            assert_eq!(
                *f,
                [0.0, 1.0, 0.0],
                "a light in {place} falls off otherwise than the game's"
            );
        }
    }
}

/// Behaviour: rendering.lighting.a-worlds-own-dungeon-lights-what-stands-in-it-by-its-own-falloff
/// **A named dungeon is drawn in its own light.** With a dungeon light naming the Drudge
/// Hideout's cells, the entry room, and the body standing in it, are drawn otherwise than the
/// plain hideout, and every one of its lights lights what stands in it by the dungeon's own
/// falloff: the control for the test above, which sees no change where none is named.
///
/// Oracle: the retail dats, a dungeon light written for them; a GPU device.
#[test]
fn a_dungeon_the_world_lights_is_drawn_in_its_own_light() {
    let scratch = dereth_dat::testing::ScratchDir::new("dungeon-light").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let hideout = std::sync::Arc::new(lit_world(
        &scratch,
        "hideout",
        &light_of(0x019E_0100, 0x019E_FFFD),
    ));
    let (before, _) = frame(&plain, &mut gpu, Some(HIDEOUT));
    let (after, falloffs) = frame(&hideout, &mut gpu, Some(HIDEOUT));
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
