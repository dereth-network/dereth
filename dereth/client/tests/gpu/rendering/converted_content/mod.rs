//! What the client draws only for a world converted from Asheron's Call 2 (`CD-ac2-*`), and the
//! guard over all of it: the game's own places draw byte for byte as they always have, whatever a
//! converted world's records name elsewhere. Each piece's own test is in its module; the harness
//! here writes records into an overlay over the retail world and draws the same places for each.
//! Fixture: the retail dats on a headless device; the places are a dungeon room with its lights,
//! cage doors and the player's body (the Drudge Hideout), a training academy room lit by its
//! torches, Colier Mine's entrance room, and the Holtburg yard with its buildings, all still at a
//! pinned noon.

#![cfg(gpu)]

mod dungeon_light;
mod falloff;
mod fog;
#[cfg(feature = "remaster")]
mod glow;
#[cfg(feature = "remaster")]
mod remaster;
mod room_light;
mod sky_tints;
mod surface_detail;

use dereth_assets::ac2_content::dungeon_light::{DungeonLight, DungeonLook};
use dereth_assets::ac2_content::surface_detail::{DetailBlend, SurfaceDetail, SurfaceDetailEntry};
use dereth_client_runtime::character::CharacterInput;
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::{CellId, DataId, Frame, LandblockId, LocalTime, Position, Quat, Vec3};
use dereth_render::device::Gpu;
use dereth_scene::world_scene::WorldScene;
use {dereth_scene::world_scene::SceneReads as _, dereth_scene::world_scene::SceneWrites as _};

/// Where a frame is drawn from: a dungeon cell, with the spot the body stands on there (or where
/// the room puts it), or the Holtburg yard.
#[derive(Clone, Copy)]
pub(super) enum Place {
    Dungeon(u32, Option<Frame>),
    Holtburg,
}

/// The Drudge Hideout's entry room, from a spot facing its cage doors.
pub(super) const HIDEOUT: Place = Place::Dungeon(
    0x019E_0114,
    Some(Frame::new(
        Vec3::new(8.117_457, -41.239_388, 0.005),
        Quat::new(0.932_085, 0.0, 0.0, -0.362_241),
    )),
);
/// A Holtburg training academy room, near enough its torches that they light the body.
pub(super) const ACADEMY: Place = Place::Dungeon(0x8602_01AD, None);
/// Colier Mine's entrance room.
pub(super) const MINE: Place = Place::Dungeon(0x01AE_032C, None);
/// The Holtburg yard's landblock.
pub(super) const HOLTBURG: u16 = 0xA9B4;
/// The world key the converted test worlds are written for.
const CONVERTED_WORLD: &str = "a converted world";

pub(super) fn store() -> RetailDatStore {
    crate::common::dat_store()
}

/// The retail world with an overlay holding `records` (each an id and its bytes), in `scratch`.
pub(super) fn converted_world(
    scratch: &dereth_dat::testing::ScratchDir,
    name: &str,
    records: &[(DataId, Vec<u8>)],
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
        CONVERTED_WORLD,
        1,
    )
    .expect("the portal overlay");
    for (id, bytes) in records {
        w.save(&portal, *id, bytes, 1, revision, 1)
            .expect("the record saved");
    }
    w.add_iteration(revision, 1).expect("the revision");
    w.flush(1).expect("flushed");
    drop(w);
    store()
        .with_overlay(&dir, Some(CONVERTED_WORLD))
        .expect("the overlay over the world")
}

/// A dungeon light for the cells `first..=last`, dark blue, without a fog.
pub(super) fn light_of(first: u32, last: u32) -> DungeonLight {
    DungeonLight {
        dungeons: vec![DungeonLook {
            first,
            last,
            ambient: [0.02, 0.02, 0.08],
            fog: None,
        }],
    }
}

/// A room light's bytes naming `cells`, every vertex of each `color`.
pub(super) fn room_light_of(cells: impl Iterator<Item = u32>, color: [u8; 3]) -> Vec<u8> {
    let cells: Vec<_> = cells
        .map(|cell| dereth_assets::ac2_content::room_light::RoomCell {
            cell,
            colors: vec![color; 4096],
        })
        .collect();
    dereth_assets::ac2_content::room_light::RoomLight::encode(&cells)
}

/// A surface detail naming `surfaces`, each detailed by `texture` at tiling 10.
pub(super) fn detail_of(surfaces: impl Iterator<Item = u32>, texture: u32) -> SurfaceDetail {
    SurfaceDetail {
        entries: surfaces
            .map(|s| SurfaceDetailEntry {
                surface: DataId(s),
                texture: DataId(texture),
                tiling: [10.0, 10.0],
                blend: DetailBlend::SignedAdd,
            })
            .collect(),
    }
}

/// One frame drawn from `store` at `place`, with Environment Detail Textures `detail`: the
/// Holtburg yard, still, or in a dungeon the player's body standing there and the camera behind
/// it, after a second of frames. With it, the attenuation each static light in the pool lights
/// what stands near it by.
pub(super) fn frame(
    store: &std::sync::Arc<RetailDatStore>,
    gpu: &mut Gpu,
    place: Place,
    detail: bool,
) -> (Vec<u8>, Vec<[f32; 3]>) {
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
        time_of_day: Some(0.5),
        game_time: Some(0.0),
        render: dereth_client_runtime::render_prefs::RenderPreferences {
            environment_detail_textures: detail,
            ..base.render
        },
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
    let falloffs = scene
        .light_pools()
        .statics
        .iter()
        .map(|l| l.d3d.attenuation)
        .collect();
    scene.release_textures(gpu);
    (rgba, falloffs)
}

/// How many bytes of two frames differ.
pub(super) fn moved(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len(), "the frames are the same size");
    a.iter().zip(b).filter(|(x, y)| x != y).count()
}

/// Behaviour: rendering.converted-content.the-games-own-places-draw-as-they-always-have-whatever-a-converted-world-names
/// **The game's own places are untouched.** A dungeon room with its lights, its cage doors and the
/// player's body, a training academy room lit by its torches, Colier Mine's entrance room and the
/// Holtburg yard's buildings, with the environment detail on, draw byte for byte the same with no
/// converted world's records and with records naming only another block's dungeon and surfaces no
/// retail place has. Two plain runs of each first, so "the same" is a measurement; and in each
/// room every static light still lights what stands in it by the game's own falloff, which the
/// pixels alone cannot show where the game's bright torches light everything near them white.
///
/// Oracle: the retail dats; a GPU device.
#[test]
fn the_games_own_places_draw_as_they_always_have_whatever_a_converted_world_names_elsewhere() {
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-content-retail").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let elsewhere = std::sync::Arc::new(converted_world(
        &scratch,
        "elsewhere",
        &[
            (
                dereth_assets::ac2_content::DUNGEON_LIGHT,
                light_of(0x0123_0100, 0x0123_01FF).encode(),
            ),
            (
                dereth_assets::ac2_content::SURFACE_DETAIL,
                detail_of(0x08FF_FF00..0x08FF_FF10, 0x0500_1786).encode(),
            ),
            (
                dereth_assets::ac2_content::ROOM_LIGHT,
                room_light_of(0x0123_0100..0x0123_0110, [200, 40, 40]),
            ),
        ],
    ));
    for (name, place) in [
        ("the Drudge Hideout", HIDEOUT),
        ("the academy", ACADEMY),
        ("Colier Mine", MINE),
        ("Holtburg", Place::Holtburg),
    ] {
        let (a, falloffs) = frame(&plain, &mut gpu, place, true);
        let (b, _) = frame(&plain, &mut gpu, place, true);
        assert_eq!(moved(&a, &b), 0, "two plain runs in {name} already differ");
        let lit = a
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 8 || p[1] > 8 || p[2] > 8)
            .count();
        assert!(
            lit > 1000,
            "{name} draws next to nothing to compare: {lit} lit pixels"
        );
        let (c, falloffs_elsewhere) = frame(&elsewhere, &mut gpu, place, true);
        assert_eq!(
            moved(&a, &c),
            0,
            "records naming nothing in {name} moved its pixels"
        );
        for f in falloffs.iter().chain(&falloffs_elsewhere) {
            assert_eq!(
                *f,
                [0.0, 1.0, 0.0],
                "a light in {name} falls off otherwise than the game's"
            );
        }
    }
}
