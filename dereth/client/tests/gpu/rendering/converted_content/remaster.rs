//! A converted world's records in the remaster (`CD-ac2-*`): its rooms in their own light, its
//! dungeons' lights falling off on what stands in them by their own falloff, and its surfaces
//! under their own detail, as the classic look draws them; and the guard over all of it, that the
//! game's own places draw in the remaster byte for byte as they always have. Each is drawn twice:
//! with retail's light alone (the remaster's box and no other) and with every box a player ticks.

use std::sync::Arc;

use dereth_client_runtime::character::CharacterInput;
use dereth_client_runtime::render_prefs::FidelityPreferences;
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::{CellId, DataId, LandblockId, LocalTime, Position};
use dereth_render::device::{DeviceConfig, Gpu};
use dereth_scene::world_scene::WorldScene;
use dereth_world_data::land_source::{LAND_RECORD, ROOMS_BY_SIGHT_REVISION};
use {dereth_scene::world_scene::SceneReads as _, dereth_scene::world_scene::SceneWrites as _};

use super::{
    converted_world, detail_of, frame, light_of, moved, room_light_of, store, Place, ACADEMY,
    HIDEOUT, HOLTBURG, MINE,
};

/// The remaster with retail's light alone: its box, and no other.
const RETAIL_LIGHT: &str = "Remaster=1";

/// The two ways the remaster is drawn here: retail's light alone, and every box a player ticks.
const BOXES: [(&str, &str); 2] = [
    ("retail's light", RETAIL_LIGHT),
    (
        "every box",
        crate::instruments::remaster_look_frames::EVERY_BOX,
    ),
];

/// One frame drawn by the remaster under `boxes` from `store` at `place`, with Environment Detail
/// Textures `detail`, on a device of its own: in a dungeon the player's body standing there and the
/// camera behind it, after a second of frames; the Holtburg yard still, after as many.
pub(super) fn remaster_frame(
    store: &Arc<RetailDatStore>,
    place: Place,
    detail: bool,
    boxes: &str,
) -> Vec<u8> {
    let device = DeviceConfig {
        width: 400,
        height: 300,
        remaster: true,
        ..DeviceConfig::default()
    };
    let mut gpu =
        Gpu::new_on(crate::common::remaster_backend(), None, &device).expect("a remaster device");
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
            fidelity: FidelityPreferences::parse_switch(boxes).expect("the boxes read"),
            ..base.render
        },
        ..base
    };
    let mut scene = WorldScene::load(store, &mut gpu, cfg).expect("the scene loads");
    if let Some((cell, at)) = spot {
        let region = dereth_world_data::landblock::load_region(store).expect("the region decodes");
        scene
            .attach_character(store, &region, &mut gpu)
            .expect("the body is created");
        let c = scene.character.as_mut().expect("a body");
        #[allow(clippy::cast_possible_truncation)] // a cell id's top 16 bits are its landblock
        c.land().load_block_cells(LandblockId((cell >> 16) as u16));
        if let Some(at) = at {
            c.teleport(Position::new(CellId(cell), at));
        }
    }
    scene
        .update_from_preferences(store, &mut gpu)
        .expect("the preferences poll");
    assert!(
        scene.draw.remaster_on(),
        "the remaster did not start on this device"
    );
    scene.wait_for_remaster_ground();
    let mut now = 0.0f64;
    let mut rgba = Vec::new();
    for _ in 0..30 {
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
        }
        scene.stream(store, &mut gpu).expect("stream");
        scene
            .update_from_preferences(store, &mut gpu)
            .expect("the preferences poll");
        scene
            .reserve_upload_arena(&mut gpu)
            .expect("reserve the arena");
        gpu.begin_frame().expect("begin");
        scene.draw(&mut gpu).expect("draw");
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
    scene.release_textures(&mut gpu);
    rgba
}

/// A converted land's record: its mark, the record's version, its land format and its converter's
/// `revision`, then no recipe, number, world or content.
fn land_record(revision: u32) -> Vec<u8> {
    [u32::from_le_bytes(*b"LAND"), 1, 1, revision, 0, 0, 0, 0, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect()
}

/// A frame's bytes folded to one number (FNV-1a), to set beside another build's.
fn fingerprint(rgba: &[u8]) -> u64 {
    rgba.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

/// The mean of a frame's bytes.
fn mean(rgba: &[u8]) -> f64 {
    #[allow(clippy::cast_precision_loss)] // a frame's bytes
    let m = rgba.iter().map(|&b| u64::from(b)).sum::<u64>() as f64 / rgba.len().max(1) as f64;
    m
}

/// How far two frames are apart, in display levels: the mean over every color byte, and the
/// share of pixels whose largest channel is more than 8 levels off.
fn apart(a: &[u8], b: &[u8]) -> (f64, f64) {
    assert_eq!(a.len(), b.len(), "the frames are the same size");
    let (mut sum, mut over, mut n) = (0u64, 0u64, 0u64);
    for (p, q) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        let d = (0..3).map(|k| p[k].abs_diff(q[k])).max().unwrap_or(0);
        sum += (0..3).map(|k| u64::from(p[k].abs_diff(q[k]))).sum::<u64>();
        over += u64::from(d > 8);
        n += 1;
    }
    #[allow(clippy::cast_precision_loss)] // a frame's pixels
    let r = (
        sum as f64 / (3 * n.max(1)) as f64,
        over as f64 * 100.0 / n.max(1) as f64,
    );
    r
}

/// Behaviour: rendering.converted-content.the-games-own-places-draw-in-the-remaster-as-they-always-have
/// **The game's own places are untouched in the remaster.** A dungeon room with its lights, its
/// cage doors and the player's body, a training academy room lit by its torches, Colier Mine's
/// entrance room and the Holtburg yard's buildings, with the environment detail on, drawn by the
/// remaster with retail's light alone and with every box, draw byte for byte the same with no
/// converted world's records and with records naming only another block's dungeon and rooms and
/// surfaces no retail place has. That world's land record is of the converter revision from which
/// a converted land's rooms are held as the game's own are: an older land holds every room of the
/// blocks near the eye, and the bounced light then meets the walls of rooms out of sight, another
/// dungeon's that lies across this one among them. Two plain runs of each first, so "the same" is
/// a measurement. Each frame's fingerprint is printed, to set beside another build's.
///
/// Oracle: the retail dats; a GPU device.
#[test]
fn the_games_own_places_draw_in_the_remaster_as_they_always_have_whatever_a_converted_world_names_elsewhere(
) {
    let _gpu = crate::common::gpu_lock();
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-content-remaster").expect("scratch");
    let plain = Arc::new(store());
    let elsewhere = Arc::new(converted_world(
        &scratch,
        "elsewhere",
        &[
            (DataId(LAND_RECORD), land_record(ROOMS_BY_SIGHT_REVISION)),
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
    for (how, boxes) in BOXES {
        for (name, place) in [
            ("the Drudge Hideout", HIDEOUT),
            ("the academy", ACADEMY),
            ("Colier Mine", MINE),
            ("Holtburg", Place::Holtburg),
        ] {
            let a = remaster_frame(&plain, place, true, boxes);
            let b = remaster_frame(&plain, place, true, boxes);
            assert_eq!(
                moved(&a, &b),
                0,
                "two plain runs in {name} with {how} already differ"
            );
            let lit = a
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 8 || p[1] > 8 || p[2] > 8)
                .count();
            assert!(
                lit > 1000,
                "{name} with {how} draws next to nothing to compare: {lit} lit pixels"
            );
            let c = remaster_frame(&elsewhere, place, true, boxes);
            eprintln!("remaster frame, {name}, {how}: {:016x}", fingerprint(&a));
            assert_eq!(
                moved(&a, &c),
                0,
                "records naming nothing in {name} moved its pixels with {how}"
            );
        }
    }
}

/// Behaviour: rendering.converted-content.the-remaster-gives-a-worlds-own-room-its-own-light
/// **A named room takes its own light in the remaster.** In the Drudge Hideout lit as a converted
/// dungeon, a room light naming every room of it, each vertex a dim gray, draws the entry room
/// otherwise than the burn of its torches does, with retail's light alone and with every box (the
/// indoor lamps among them); and a brighter gray lights the same room brighter.
///
/// Oracle: the retail dats, a room light written for them; a GPU device.
#[test]
fn a_room_the_world_lights_takes_its_own_light_in_the_remaster() {
    let _gpu = crate::common::gpu_lock();
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-room-light-remaster").expect("scratch");
    let dungeon = (
        dereth_assets::ac2_content::DUNGEON_LIGHT,
        light_of(0x019E_0100, 0x019E_FFFD).encode(),
    );
    let burned = Arc::new(converted_world(
        &scratch,
        "burned",
        std::slice::from_ref(&dungeon),
    ));
    let lit = |name: &str, gray: u8| {
        Arc::new(converted_world(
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
    let (dim_world, bright_world) = (lit("dim", 40), lit("bright", 160));
    for (how, boxes) in BOXES {
        let before = remaster_frame(&burned, HIDEOUT, true, boxes);
        let dim = remaster_frame(&dim_world, HIDEOUT, true, boxes);
        let bright = remaster_frame(&bright_world, HIDEOUT, true, boxes);
        let changed = moved(&before, &dim);
        eprintln!(
            "remaster room light, {how}: {changed} of {} bytes moved; mean {:.1} dim, {:.1} bright",
            before.len(),
            mean(&dim),
            mean(&bright)
        );
        assert!(
            changed > before.len() / 10,
            "the room's own light changed little with {how}: {changed}"
        );
        assert!(
            mean(&bright) > mean(&dim) + 10.0,
            "a brighter record lit the room no brighter with {how}: {:.1} against {:.1}",
            mean(&bright),
            mean(&dim)
        );
    }
}

/// Behaviour: rendering.converted-content.the-remaster-lights-what-stands-in-a-worlds-own-dungeon-by-its-own-falloff
/// **A named dungeon is lit in the remaster as the classic look lights it.** With a dungeon light
/// naming the Drudge Hideout's cells and a room light naming its rooms, and the same for the
/// training academy's, whose torches light the body standing near them, the remaster with
/// retail's light alone draws each room, what stands in it and the body as the classic look
/// draws them: as near as it draws the plain room to the classic look's plain room, where the
/// game's light model is the same in both. Each of the dungeon's lights lights what stands in it
/// by the dungeon's own falloff, and the walls take the room's own light.
///
/// Oracle: the retail dats, a dungeon light and room light written for them; a GPU device.
#[test]
fn a_dungeon_the_world_lights_is_drawn_in_the_remaster_as_the_classic_look_draws_it() {
    let _gpu = crate::common::gpu_lock();
    let scratch =
        dereth_dat::testing::ScratchDir::new("ac2-dungeon-light-remaster").expect("scratch");
    let plain = Arc::new(store());
    for (name, place, block) in [
        ("the Drudge Hideout", HIDEOUT, 0x019E_0000u32),
        ("the academy", ACADEMY, 0x8602_0000),
    ] {
        let world = Arc::new(converted_world(
            &scratch,
            &format!("{block:08x}"),
            &[
                (
                    dereth_assets::ac2_content::DUNGEON_LIGHT,
                    light_of(block | 0x0100, block | 0xFFFD).encode(),
                ),
                (
                    dereth_assets::ac2_content::ROOM_LIGHT,
                    room_light_of((block | 0x0100)..(block | 0x0200), [90, 70, 50]),
                ),
            ],
        ));
        let mut classic_gpu = crate::common::test_gpu(400, 300);
        let (classic_plain, _) = frame(&plain, &mut classic_gpu, place, true);
        let (classic_own, _) = frame(&world, &mut classic_gpu, place, true);
        drop(classic_gpu);
        let remaster_plain = remaster_frame(&plain, place, true, RETAIL_LIGHT);
        let remaster_own = remaster_frame(&world, place, true, RETAIL_LIGHT);
        let base = apart(&classic_plain, &remaster_plain);
        let own = apart(&classic_own, &remaster_own);
        let changed = moved(&remaster_plain, &remaster_own);
        eprintln!(
            "remaster against classic in {name}: plain {:.2} levels, {:.2}% over 8; converted \
             {:.2} levels, {:.2}% over 8; {changed} of {} bytes moved",
            base.0,
            base.1,
            own.0,
            own.1,
            remaster_own.len()
        );
        assert!(
            changed > remaster_own.len() / 10,
            "{name}'s own light changed little in the remaster: {changed}"
        );
        assert!(
            own.0 <= base.0 + 0.5 && own.1 <= base.1 + 1.0,
            "the remaster draws {name}, converted, farther from the classic look than plain: \
             {own:?} against {base:?}"
        );
    }
}

/// Behaviour: rendering.converted-content.the-remaster-details-a-worlds-own-surface-by-its-own-picture
/// **A named surface takes its own detail in the remaster, under the same option.** With a surface
/// detail naming Holtburg's surfaces, buildings', rooms' and placed objects' alike, each detailed
/// by another picture than its class's and laid on by a signed add, the environment detail moves
/// the remaster's Holtburg away from the frame its class's detail draws, with retail's light alone
/// and with every box; with the option off, the frame is the plain one byte for byte.
///
/// Oracle: the retail dats, a surface detail written for them; a GPU device.
#[test]
fn a_surface_the_world_details_takes_its_own_picture_in_the_remaster_only_with_the_option_on() {
    let _gpu = crate::common::gpu_lock();
    let scratch =
        dereth_dat::testing::ScratchDir::new("ac2-surface-detail-remaster").expect("scratch");
    let plain = Arc::new(store());
    let world = Arc::new(converted_world(
        &scratch,
        "every",
        &[(
            dereth_assets::ac2_content::SURFACE_DETAIL,
            detail_of(0x0800_0000..0x0801_0000, 0x0500_1786).encode(),
        )],
    ));
    for (how, boxes) in BOXES {
        let class_on = remaster_frame(&plain, Place::Holtburg, true, boxes);
        let off = remaster_frame(&plain, Place::Holtburg, false, boxes);
        assert!(
            moved(&class_on, &off) > 0,
            "the class's detail moves nothing here with {how}, so this cannot see"
        );
        let own_on = remaster_frame(&world, Place::Holtburg, true, boxes);
        let own_off = remaster_frame(&world, Place::Holtburg, false, boxes);
        let changed = moved(&class_on, &own_on);
        eprintln!(
            "remaster surface detail, {how}: {changed} of {} bytes moved from the class's detail",
            class_on.len()
        );
        assert!(
            changed > class_on.len() / 50,
            "the surfaces' own detail drew little of its own with {how}: {changed}"
        );
        assert_eq!(
            moved(&off, &own_off),
            0,
            "with the option off, a surface's own detail was still drawn with {how}"
        );
    }
}
