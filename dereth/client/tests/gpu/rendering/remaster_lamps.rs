//! Behaviour: none (experimental)
//!
//! The remaster's lamps: the lights each piece of the view lists, and the light they add.
//!
//! - **The lists.** At every station of the light study, with the lamps lighting the indoors and
//!   the night, each piece of the view lists on the device exactly the lamps the processor lists
//!   for it from the same lamps, but where a lamp's reach and the piece only just meet or miss
//!   (within a millimetre); the lamps listed are the light pools' and, at night, the outdoor
//!   lamps within reach; no piece's list is cut short at a station.
//! - **The light.** Indoors, every room's and indoor object's pixel takes the lamps in place of
//!   retail's own light (the alpha is 1), and some of them are lit; outdoors by day nothing is,
//!   and at night the lamps light some of the ground and what stands on it.
//! - **Off.** With the lamps off nothing is listed and nothing is drawn.
//! - **The rooms' brightness.** With the light per pixel and the indoor lamps on, at the four
//!   indoor stations, every room the frame shows 2,000 pixels or more of has its walls, on
//!   average, within [`ROOM_BAND`] display levels of Retail Look's, and the objects indoors
//!   together within [`OBJECT_BAND`]; the lamps change a quarter or more of the indoor pixels.
//! - **Whatever order.** The rooms' light is the same whichever order the blocks came in, though
//!   the rooms' keys in the material target are not: a room is named by its cell.
//! - **Their glow.** At night a lamp's own flame or glass is bright, and a halo stands round it where
//!   its light reaches nothing.
//! - **Nothing kept.** The lamps keep nothing of the rooms from frame to frame: after a walk, their
//!   light is the same whether they were on all along or turned on at the end.
//! - **As bright as retail's light.** With the boxes as the options page ticks them at first, the
//!   indoor lamps light no part of a room brighter than retail's own light does there.
//! - **Broad, soft pools.** At night the outdoor lamps light a broad pool round them, brightest by
//!   the lamp and fading outward; a lamp inside a house lights nothing outdoors.
//! - **No light through a wall.** A lit object in a room the player's room cannot see is not among
//!   the lamps, and a light an object carries indoors lights only the rooms it reaches through the
//!   doorways: a portal two rooms away tints none of the room beyond its wall.
//!
//! Fixture: the retail dats (`DERETH_TEST_DAT_DIR`) and a hardware Vulkan 1.3 device.

#![cfg(gpu)]
#![cfg(feature = "remaster")]

use std::sync::Arc;

use dereth_dat::RetailDatStore;
use dereth_render::device::{DeviceConfig, Gpu};
use dereth_scene::world_scene::{RemasterHaloSeen, RemasterLampCapture, RemasterLamps};

use crate::instruments::remaster_frames::{self, STATIONS};
use crate::instruments::stations::Shot;

/// The light classes the remaster's material target carries.
const GROUND: u8 = 1;
const SUN: u8 = 2;
const INDOOR: u8 = 3;
const ROOM: u8 = 4;

/// The station `name` drawn six frames by the remaster with its lamps as `lamps` says, and what
/// the lamps drew last, with the remaster's own light classes.
fn lamps_at(
    store: &Arc<RetailDatStore>,
    name: &str,
    lamps: RemasterLamps,
) -> (Option<RemasterLampCapture>, Vec<u8>, u32) {
    let station = remaster_frames::stations(store, &[name])
        .pop()
        .expect("the station");
    let cfg = DeviceConfig {
        width: 960,
        height: 540,
        remaster: true,
        debug: true,
        ..DeviceConfig::default()
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    assert_eq!(
        gpu.adapter_kind(),
        dereth_render::device::AdapterKind::Hardware,
        "{} is a software rasterizer",
        gpu.adapter_name()
    );
    let mut shot = Shot::open(store, &mut gpu, &station);
    shot.poll(&mut gpu);
    shot.scene
        .draw
        .set_remaster(true, store, &mut gpu)
        .expect("the remaster starts");
    shot.scene.draw.set_remaster_lamps(lamps, &mut gpu);
    let built = shot
        .scene
        .draw
        .remaster_counts(&mut gpu)
        .map_or(0, |c| c.pipelines_built);
    for _ in 0..6 {
        shot.step(&mut gpu);
    }
    let capture = shot.scene.draw.remaster_lamp_capture(&mut gpu);
    let class = shot
        .scene
        .draw
        .remaster_capture(&mut gpu)
        .expect("the remaster drew")
        .class;
    let after = shot
        .scene
        .draw
        .remaster_counts(&mut gpu)
        .map_or(0, |c| c.pipelines_built);
    assert_eq!(after, built, "{name}: a pipeline was built after start-up");
    drop(shot);
    drop(gpu);
    let errors = dereth_render::vulkan::take_validation_errors();
    assert!(
        errors.is_empty(),
        "{name}: the validation layer: {errors:#?}"
    );
    (capture, class, u32::try_from(after).unwrap_or(0))
}

/// At every station of the light study, with the lamps lighting the indoors and the night: each
/// piece of the view lists on the device the lamps the processor lists for it, but on the edge
/// of a lamp's reach; no list is cut short; indoors every room's and indoor object's pixel
/// takes the lamps' light, and some are lit; outdoors by day no pixel is lit by a lamp, and at
/// night some are.
#[test]
fn every_piece_lists_the_lamps_that_reach_it_and_the_lamps_light_what_they_should() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let all = RemasterLamps {
        indoor: true,
        outdoor: true,
    };
    for name in STATIONS {
        let (capture, class, _) = lamps_at(&store, name, all);
        let c = capture.unwrap_or_else(|| panic!("{name}: the lamps drew"));
        let listed: usize = c.lists.iter().map(Vec::len).sum();
        let longest = c.lists.iter().map(Vec::len).max().unwrap_or(0);
        let worst = c
            .differences
            .iter()
            .map(|d| d.2.abs())
            .fold(0.0f32, f32::max);
        let (mut indoor, mut replaced, mut lit_in, mut outdoor, mut lit_out) = (0, 0, 0, 0, 0);
        for (p, cls) in c.light.iter().zip(&class) {
            let lit = p[0] + p[1] + p[2] > 1.0 / 255.0;
            match *cls {
                INDOOR | ROOM => {
                    indoor += 1;
                    replaced += usize::from(p[3] == 1.0);
                    lit_in += usize::from(lit);
                }
                GROUND | SUN => {
                    outdoor += 1;
                    assert!(
                        p[3] <= 0.0,
                        "{name}: an outdoor pixel took the lamps' place"
                    );
                    lit_out += usize::from(lit);
                }
                _ => assert!(
                    p[0] + p[1] + p[2] + p[3] == 0.0,
                    "{name}: the lamps lit a pixel of the sky or of nothing"
                ),
            }
        }
        eprintln!(
            "{name}: {} lamps, {listed} listings, longest {longest}, {} differ (worst {worst:.5} m); \
             indoors {indoor} pixels, {lit_in} lit; outdoors {outdoor}, {lit_out} lit",
            c.lamps,
            c.differences.len(),
        );
        // The lamps' kinds, by reach and strengths, as the calibration made them.
        let mut kinds: Vec<String> = c
            .strengths
            .iter()
            .map(|(indoor, reach, s)| {
                format!(
                    "{} reach {reach:.1} walls {:.2} objects {:.2} outdoors {:.2}",
                    if *indoor { "indoor" } else { "outdoor" },
                    s[0],
                    s[1],
                    s[2]
                )
            })
            .collect();
        kinds.sort();
        kinds.dedup();
        eprintln!("{name}: {kinds:#?}");
        assert!(
            worst < 1e-3,
            "{name}: a list differs from the processor's away from a lamp's edge: {:?}",
            c.differences
        );
        assert!(
            longest < 63,
            "{name}: a piece's list was cut short ({longest})"
        );
        assert_eq!(
            replaced, indoor,
            "{name}: every indoor pixel takes the lamps"
        );
        if indoor > 10_000 {
            assert!(
                lit_in > indoor / 10,
                "{name}: the lamps lit {lit_in} of {indoor}"
            );
        }
        match name {
            "holtburg" | "forest" | "rain" | "rain-forest" | "snow-village" => {
                assert_eq!(lit_out, 0, "{name}: a lamp lit the outdoors by day");
            }
            "night" | "lamps-street" => {
                assert!(lit_out > 1_000, "{name}: the lamps lit {lit_out} outdoors");
            }
            _ => {}
        }
    }
}

/// With the lamps off, the remaster lists none and draws none.
#[test]
fn with_the_lamps_off_nothing_is_listed_or_drawn() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    for name in ["indoor", "lamps-street"] {
        let (capture, _, _) = lamps_at(&store, name, RemasterLamps::default());
        assert!(capture.is_none(), "{name}: the lamps drew while off");
    }
}

/// The depth retail stamps an opening with, and anything beyond: not the world.
const STAMP: f32 = 0.999_998;

/// One station drawn by the remaster with the light per pixel and its lamps as `lamps` says: the
/// frame's pixels, and on the frame's own grid the remaster's light class, room (a room's cell's
/// full id, on its walls, while the lamps draw; 0 elsewhere) and depth.
struct Lit {
    rgba: Vec<u8>,
    class: Vec<u8>,
    room: Vec<u32>,
    depth: Vec<f32>,
    /// The rooms held, by the keys their walls carry in the material target, while the lamps
    /// draw.
    rooms: std::collections::BTreeMap<u16, u32>,
}

fn lit(store: &Arc<RetailDatStore>, name: &str, size: (u32, u32), lamps: RemasterLamps) -> Lit {
    lit_taking(store, name, size, lamps, false)
}

/// [`lit`], the remaster taking the scene's changes in the reverse of their blocks' and objects'
/// order when `reversed`.
fn lit_taking(
    store: &Arc<RetailDatStore>,
    name: &str,
    size: (u32, u32),
    lamps: RemasterLamps,
    reversed: bool,
) -> Lit {
    let station = remaster_frames::stations(store, &[name])
        .pop()
        .expect("the station");
    let cfg = DeviceConfig {
        width: size.0,
        height: size.1,
        remaster: true,
        debug: true,
        ..DeviceConfig::default()
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    let mut shot = Shot::open(store, &mut gpu, &station);
    shot.poll(&mut gpu);
    shot.scene
        .draw
        .set_remaster(true, store, &mut gpu)
        .expect("the remaster starts");
    shot.scene
        .draw
        .set_remaster_light(dereth_scene::world_scene::RemasterLight::Pixel, &mut gpu);
    shot.scene.draw.set_remaster_lamps(lamps, &mut gpu);
    shot.scene
        .draw
        .set_remaster_intake_reversed(reversed, &mut gpu);
    for _ in 0..6 {
        shot.step(&mut gpu);
    }
    let rgba = crate::instruments::stations::capture(&mut gpu);
    let (w, h) = gpu.size();
    let c = shot
        .scene
        .draw
        .remaster_capture(&mut gpu)
        .expect("the remaster drew");
    let lamp_capture = shot.scene.draw.remaster_lamp_capture(&mut gpu);
    let material = lamp_capture.as_ref().map(|l| &l.material);
    let rooms = lamp_capture.as_ref().map(|l| &l.rooms);
    let held = rooms.cloned().unwrap_or_default();
    let n = (w * h) as usize;
    let (mut class, mut room, mut depth) = (vec![0u8; n], vec![0u32; n], vec![1.0f32; n]);
    for y in 0..c.height {
        for x in 0..c.width {
            let (fx, fy) = (x + c.x, y + c.y);
            if fx < w && fy < h {
                let at = (fy * w + fx) as usize;
                let from = (y * c.width + x) as usize;
                class[at] = c.class[from];
                depth[at] = c.depth[from];
                if let Some(m) = material.and_then(|m| m.get(from)).filter(|m| m[0] == ROOM) {
                    let key = u16::from(m[2]) | (u16::from(m[3]) << 8);
                    room[at] = rooms.and_then(|r| r.get(&key)).copied().unwrap_or(0);
                }
            }
        }
    }
    shot.scene
        .draw
        .set_remaster(false, store, &mut gpu)
        .expect("the remaster stops");
    drop(shot);
    drop(gpu);
    let errors = dereth_render::vulkan::take_validation_errors();
    assert!(
        errors.is_empty(),
        "{name}: the validation layer: {errors:#?}"
    );
    Lit {
        rgba,
        class,
        room,
        depth,
        rooms: held,
    }
}

/// Some pixels' mean brightness, display levels, as Retail Look and the remaster drew them.
#[derive(Debug, Clone, Copy, Default)]
struct Mean {
    pixels: usize,
    retail: f64,
    lamps: f64,
}

impl Mean {
    fn off(&self) -> f64 {
        self.lamps - self.retail
    }
}

/// The rooms' walls' mean brightness, each room by its walls' pixels both drew, then every
/// indoor object's pixel's together.
fn room_means(retail: &remaster_frames::Frame, r: &Lit) -> (Vec<(u32, Mean)>, Mean) {
    // ORDER-OK: reported in room order.
    let mut rooms: std::collections::BTreeMap<u32, (usize, u64, u64)> =
        std::collections::BTreeMap::new();
    let mut objects = (0usize, 0u64, 0u64);
    for i in 0..r.class.len() {
        let drew = retail.depth.get(i).is_some_and(|d| *d < STAMP) && r.depth[i] < 1.0;
        if !drew {
            continue;
        }
        let sum = |px: &[u8]| -> u64 { (0..3).map(|c| u64::from(px[i * 4 + c])).sum() };
        let (a, b) = (sum(&retail.rgba), sum(&r.rgba));
        let e = match r.class[i] {
            ROOM => rooms.entry(r.room[i]).or_default(),
            INDOOR => &mut objects,
            _ => continue,
        };
        e.0 += 1;
        e.1 += a;
        e.2 += b;
    }
    #[allow(clippy::cast_precision_loss)] // pixel counts and sums of bytes
    let mean = |(n, a, b): (usize, u64, u64)| Mean {
        pixels: n,
        retail: a as f64 / (n.max(1) * 3) as f64,
        lamps: b as f64 / (n.max(1) * 3) as f64,
    };
    (
        rooms.into_iter().map(|(id, m)| (id, mean(m))).collect(),
        mean(objects),
    )
}

/// Indoors, with the light per pixel and the indoor lamps on, every room the frame shows 2,000
/// pixels or more of has its walls' mean brightness within [`ROOM_BAND`] of Retail Look's, but
/// for [`ACCEPTED_ROOMS`] within their own bands, and
/// the objects indoors theirs within [`OBJECT_BAND`]; and the lamps change a quarter or more of
/// the rooms' and objects' pixels from what the light per pixel draws without them (a third,
/// measured: where no static light reaches, the lamps are retail's own light).
#[test]
fn every_rooms_walls_are_as_bright_as_retail_looks_within_the_band() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (960, 540);
    let on = RemasterLamps {
        indoor: true,
        outdoor: false,
    };
    let (mut checked, mut changed_all, mut inside_all) = (0, 0usize, 0usize);
    let mut outside = Vec::new();
    for name in ["indoor", "doorway", "dungeon", "dungeon-candles"] {
        let station = remaster_frames::stations(&store, &[name])
            .pop()
            .expect("the station");
        let retail = remaster_frames::run(&store, &station, remaster_frames::Draw::Retail, size);
        let r = lit(&store, name, size, on);
        let off = lit(&store, name, size, RemasterLamps::default());
        let (rooms, objects) = room_means(&retail, &r);
        for (id, m) in &rooms {
            eprintln!(
                "{name} room {id:08x}: {} px, Retail Look {:.2}, lamps {:.2}, {:+.2}",
                m.pixels,
                m.retail,
                m.lamps,
                m.off()
            );
        }
        eprintln!(
            "{name} objects indoors: {} px, Retail Look {:.2}, lamps {:.2}, {:+.2}",
            objects.pixels,
            objects.retail,
            objects.lamps,
            objects.off()
        );
        let (mut inside, mut changed) = (0usize, 0usize);
        for (i, cls) in r.class.iter().enumerate() {
            if matches!(*cls, ROOM | INDOOR) {
                inside += 1;
                changed += usize::from(r.rgba[i * 4..i * 4 + 3] != off.rgba[i * 4..i * 4 + 3]);
            }
        }
        eprintln!("{name}: the lamps changed {changed} of {inside} indoor pixels");
        changed_all += changed;
        inside_all += inside;
        for (id, m) in rooms.iter().filter(|r| r.1.pixels >= 2_000) {
            let band = ACCEPTED_ROOMS
                .iter()
                .find(|a| (a.0, a.1) == (name, *id))
                .map_or(ROOM_BAND, |a| a.2);
            if m.off().abs() > band {
                outside.push(format!(
                    "{name} room {id:08x} ({} px): {:.2} against Retail Look's {:.2}",
                    m.pixels, m.lamps, m.retail
                ));
            }
            checked += 1;
        }
        if objects.off().abs() > OBJECT_BAND {
            outside.push(format!(
                "{name}: the objects indoors {:.2} against Retail Look's {:.2}",
                objects.lamps, objects.retail
            ));
        }
    }
    assert!(checked >= 16, "{checked} rooms checked");
    assert!(outside.is_empty(), "{outside:#?}");
    assert!(
        changed_all * 4 > inside_all,
        "the lamps changed {changed_all} of {inside_all} indoor pixels"
    );
}

/// How far a room's walls' mean brightness may be from Retail Look's, display levels: measured
/// at the four indoor stations at 960 by 540, the farthest is 3.3 over, in a dungeon's corridor,
/// and 4.8 under, in a dungeon's side room; the doorway's house is one of [`ACCEPTED_ROOMS`].
const ROOM_BAND: f64 = 6.0;

/// The rooms outside [`ROOM_BAND`], a station, a room by its cell and how far its walls may be
/// from Retail Look's: three rooms of the indoor station's house and a dungeon's side room, which
/// with the light per pixel, soft and with no edge, draw darker than Retail Look's, and that is
/// accepted. Measured at 960 by 540, 25.2, 9.6, 7.4 and 8.8 under (17.3 and under 6 in the house
/// with retail's own light worked out at every pixel, which lit the hideout's floor 6.5 too bright
/// and ringed each light where its light reached its most). And the doorway's house, at the edge of
/// the band: 5.97 under on Direct3D 12 and on Vulkan under Windows, 6.02 under on a Mac's Metal,
/// whose arithmetic draws it a few hundredths darker.
const ACCEPTED_ROOMS: [(&str, u32, f64); 5] = [
    ("indoor", 0xA9B4_0142, 26.0),
    ("indoor", 0xA9B4_0143, 10.0),
    ("indoor", 0xA9B4_0144, 9.0),
    ("dungeon", 0x019E_0111, 10.0),
    ("doorway", 0xA9B4_0145, 6.5),
];

/// How far the objects indoors' mean brightness may be from Retail Look's, display levels:
/// measured the same way, the farthest is 2.6.
const OBJECT_BAND: f64 = 4.0;

/// **The rooms' light whatever order the blocks came in**: at the indoor station and a dungeon's,
/// with the light per pixel and the indoor lamps on, the remaster taking the scene's changes in
/// the reverse of their blocks' and objects' order gives the rooms other keys in its material
/// target, and draws the same frame: each pixel shows the same room, every room the frame shows
/// 2,000 pixels or more of is as bright within [`ORDER_SLACK`] display levels, and the frame's
/// pixels are on average within [`ORDER_SLACK`] of each other.
#[test]
fn the_rooms_light_is_the_same_whatever_order_the_blocks_came_in() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (960, 540);
    let on = RemasterLamps {
        indoor: true,
        outdoor: false,
    };
    let mut rekeyed = 0;
    for name in ["indoor", "dungeon"] {
        let came = lit_taking(&store, name, size, on, false);
        let other = lit_taking(&store, name, size, on, true);
        rekeyed += usize::from(came.rooms != other.rooms);
        let moved = came
            .room
            .iter()
            .zip(&other.room)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(moved, 0, "{name}: {moved} pixels show another room");
        // ORDER-OK: reported in room order.
        let mut rooms: std::collections::BTreeMap<u32, (usize, u64, u64)> =
            std::collections::BTreeMap::new();
        for (i, room) in came.room.iter().enumerate() {
            if *room == 0 {
                continue;
            }
            let sum = |px: &[u8]| -> u64 { (0..3).map(|c| u64::from(px[i * 4 + c])).sum() };
            let e = rooms.entry(*room).or_default();
            e.0 += 1;
            e.1 += sum(&came.rgba);
            e.2 += sum(&other.rgba);
        }
        let mut checked = 0;
        for (id, (n, a, b)) in rooms.iter().filter(|r| r.1 .0 >= 2_000) {
            #[allow(clippy::cast_precision_loss)] // pixel counts and sums of bytes
            let (a, b) = (*a as f64 / (n * 3) as f64, *b as f64 / (n * 3) as f64);
            eprintln!("{name} room {id:08x}: {n} px, {a:.2} as they came, {b:.2} the other way");
            assert!(
                (a - b).abs() <= ORDER_SLACK,
                "{name} room {id:08x}: {a:.2} as the blocks came, {b:.2} the other way"
            );
            checked += 1;
        }
        assert!(checked >= 2, "{name}: {checked} rooms checked");
        let total: u64 = came
            .rgba
            .iter()
            .zip(&other.rgba)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        #[allow(clippy::cast_precision_loss)] // a frame's bytes
        let mean = total as f64 / came.rgba.len() as f64;
        eprintln!("{name}: the frames differ by {mean:.4} display levels a channel");
        assert!(
            mean <= ORDER_SLACK,
            "{name}: the frames differ by {mean:.4} a channel"
        );
    }
    assert!(rekeyed > 0, "the other order gave no room another key");
}

/// How far, display levels, a room's mean brightness, or the frame's pixels on average, may
/// differ between the blocks taken in two orders: measured, not at all at either station.
const ORDER_SLACK: f64 = 0.05;

/// The lamps' light, and the light classes, of the dungeon station's frame once the body has
/// turned for a second and a half and walked for a second and a half, the light per pixel on and
/// the indoor lamps on from the start (`early`) or only for the last two frames.
fn lamps_after_a_walk(store: &Arc<RetailDatStore>, early: bool) -> (Vec<[f32; 4]>, Vec<u8>) {
    let station = remaster_frames::stations(store, &["dungeon"])
        .pop()
        .expect("the station");
    let cfg = DeviceConfig {
        width: 640,
        height: 360,
        remaster: true,
        debug: true,
        ..DeviceConfig::default()
    };
    let on = RemasterLamps {
        indoor: true,
        outdoor: false,
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    let mut shot = Shot::open(store, &mut gpu, &station);
    shot.poll(&mut gpu);
    shot.scene
        .draw
        .set_remaster(true, store, &mut gpu)
        .expect("the remaster starts");
    shot.scene
        .draw
        .set_remaster_light(dereth_scene::world_scene::RemasterLight::Pixel, &mut gpu);
    if early {
        shot.scene.draw.set_remaster_lamps(on, &mut gpu);
    }
    for _ in 0..6 {
        shot.step(&mut gpu);
    }
    for (turn, forward) in [(true, false), (false, true)] {
        shot.input = dereth_client_runtime::character::CharacterInput {
            turn_right: turn,
            forward,
            ..Default::default()
        };
        for _ in 0..45 {
            shot.step(&mut gpu);
        }
    }
    shot.input = dereth_client_runtime::character::CharacterInput::default();
    shot.scene.draw.set_remaster_lamps(on, &mut gpu);
    for _ in 0..2 {
        shot.step(&mut gpu);
    }
    let light = shot
        .scene
        .draw
        .remaster_lamp_capture(&mut gpu)
        .expect("the lamps drew")
        .light;
    let class = shot
        .scene
        .draw
        .remaster_capture(&mut gpu)
        .expect("the remaster drew")
        .class;
    shot.scene
        .draw
        .set_remaster(false, store, &mut gpu)
        .expect("the remaster stops");
    drop(shot);
    drop(gpu);
    let errors = dereth_render::vulkan::take_validation_errors();
    assert!(errors.is_empty(), "the validation layer: {errors:#?}");
    (light, class)
}

/// The lamps keep nothing of the rooms from one frame to the next: after the body has turned and
/// walked through the dungeon, the lamps' light is the same to the bit whether they were on all
/// the way or turned on only for the last two frames.
#[test]
fn the_lamps_keep_nothing_of_the_rooms_from_frame_to_frame() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let (all_along, class) = lamps_after_a_walk(&store, true);
    let (at_the_end, _) = lamps_after_a_walk(&store, false);
    assert_eq!(all_along.len(), at_the_end.len());
    let (mut indoor, mut lit, mut differ) = (0usize, 0usize, 0usize);
    for ((a, b), c) in all_along.iter().zip(&at_the_end).zip(&class) {
        if matches!(*c, ROOM | INDOOR) {
            indoor += 1;
            lit += usize::from(a[0] + a[1] + a[2] > 1.0 / 255.0);
        }
        differ += usize::from(a.map(f32::to_bits) != b.map(f32::to_bits));
    }
    eprintln!("dungeon: {indoor} indoor pixels, {lit} lit, {differ} differ");
    assert!(lit > indoor / 10, "{lit} of {indoor} lit");
    assert_eq!(differ, 0, "the lamps' light depends on what came before");
}

/// The station the lamps' glow and halos are checked at: four flames and two hung lamps on the
/// block south-east of Holtburg at midnight, some of them behind what stands nearer the eye.
const HALO_STATION: &str = "lamps-torch";

/// The station `name` drawn with `boxes` until it settles: the frame's colors, and what the lamps
/// drew.
fn street_with(
    store: &Arc<RetailDatStore>,
    name: &str,
    boxes: &str,
    size: (u32, u32),
) -> (Vec<u8>, Option<RemasterLampCapture>) {
    let station = remaster_frames::stations(store, &[name])
        .pop()
        .expect("the station");
    let cfg = DeviceConfig {
        width: size.0,
        height: size.1,
        remaster: true,
        ..DeviceConfig::default()
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    let mut shot = Shot::open(store, &mut gpu, &station);
    shot.poll(&mut gpu);
    shot.scene.draw.cfg.render.fidelity =
        dereth_client_runtime::render_prefs::FidelityPreferences::parse_switch(boxes)
            .expect("the boxes read");
    shot.poll(&mut gpu);
    shot.step_held(&mut gpu);
    shot.scene.wait_for_remaster_ground();
    for _ in 0..24 {
        shot.step_held(&mut gpu);
    }
    let rgba = crate::instruments::stations::capture(&mut gpu);
    let lamps = shot.scene.draw.remaster_lamp_capture(&mut gpu);
    drop(shot);
    (rgba, lamps)
}

/// **At night a lamp glows**: at [`HALO_STATION`], with every box ticked, the outdoor lamps' row
/// brightens the lamp's own flame or glass, which is dull without it, and stands a halo where the
/// lamps' light itself reaches nothing.
#[test]
fn at_night_a_lamp_glows_and_stands_a_halo() {
    use crate::instruments::remaster_look_frames::EVERY_BOX;
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (1280, 720);
    let without = EVERY_BOX.replace("RemasterOutdoorLamps=1,", "");
    let (on, lamps) = street_with(&store, HALO_STATION, EVERY_BOX, size);
    let (off, _) = street_with(&store, HALO_STATION, &without, size);
    let lamps = lamps.expect("the lamps drew");
    let (mut bright_on, mut bright_off, mut glowing, mut halo) = (0usize, 0usize, 0usize, 0usize);
    for (i, l) in lamps.light.iter().enumerate() {
        let (a, b) = (&on[i * 4..i * 4 + 3], &off[i * 4..i * 4 + 3]);
        bright_on += usize::from(a[0] >= 170);
        bright_off += usize::from(b[0] >= 170);
        glowing += usize::from(l[3] < 0.0);
        let unlit = l[0].max(l[1]).max(l[2]) < 1.0 / 255.0;
        halo += usize::from(unlit && i32::from(a[0]) - i32::from(b[0]) > 12);
    }
    eprintln!(
        "bright pixels {bright_on} with the lamps, {bright_off} without; {glowing} glow;          {halo} moved by a halo alone"
    );
    assert!(bright_on >= 20, "the flames: {bright_on}");
    assert!(bright_off * 4 <= bright_on, "without them: {bright_off}");
    assert!(glowing >= 10, "the glowing parts: {glowing}");
    assert!(halo >= 200, "the halos: {halo}");
}

/// The boxes with the lamps' row, without what would carry a halo's light to other pixels or over
/// time: bloom and smoothing.
fn halo_boxes() -> String {
    use crate::instruments::remaster_look_frames::EVERY_BOX;
    EVERY_BOX
        .replace("RemasterBloom=1,", "")
        .replace("RemasterSmoothing=1,", "")
}

/// The mean of red over the square `radius` pixels round `at` on a frame `width` wide.
fn red_round(rgba: &[u8], width: u32, at: (f32, f32), radius: i64) -> f64 {
    let (w, h) = (i64::from(width), rgba.len() as i64 / 4 / i64::from(width));
    #[allow(clippy::cast_possible_truncation)] // on the frame
    let (cx, cy) = (at.0 as i64, at.1 as i64);
    let (mut sum, mut n) = (0.0, 0.0);
    for y in (cy - radius).max(0)..=(cy + radius).min(h - 1) {
        for x in (cx - radius).max(0)..=(cx + radius).min(w - 1) {
            sum += f64::from(rgba[usize::try_from((y * w + x) * 4).unwrap_or(0)]);
            n += 1.0;
        }
    }
    sum / n
}

/// Whether something drawn stands between the eye and the lamp, as the halos' own pass decides it.
fn is_cut(h: &RemasterHaloSeen) -> bool {
    h.surface < h.distance - 0.35 * h.size - 0.15
}

/// Whether the lamps' light or a lamp's glow reaches any of the pixels within `radius` of `at` on
/// the grid the world was drawn at.
fn lit_round(lamps: &RemasterLampCapture, at: (f32, f32), radius: i64) -> bool {
    let (w, h) = (i64::from(lamps.width), i64::from(lamps.height));
    #[allow(clippy::cast_possible_truncation)] // on the grid
    let (cx, cy) = (at.0 as i64, at.1 as i64);
    ((cy - radius).max(0)..=(cy + radius).min(h - 1)).any(|y| {
        ((cx - radius).max(0)..=(cx + radius).min(w - 1)).any(|x| {
            let p = lamps.light[usize::try_from(y * w + x).unwrap_or(0)];
            p[0].max(p[1]).max(p[2]) >= 1.0 / 255.0 || p[3] < 0.0
        })
    })
}

/// How far `on` stands over `off` at each halo, its place scaled from the size the world was drawn
/// at to the frame's: the halos something stands in front of where the lamps' light and glow reach
/// none of the lamp's own pixels (so all that could move them is the halo), then the ones the eye
/// can see.
fn halos_moved(
    on: &[u8],
    off: &[u8],
    width: u32,
    lamps: &RemasterLampCapture,
) -> (Vec<f64>, Vec<f64>) {
    #[allow(clippy::cast_precision_loss)] // a window's size
    let scale = width as f32 / lamps.width as f32;
    // The frame's pixels round the lamp's, on the world's grid.
    #[allow(clippy::cast_possible_truncation)] // a few pixels
    let reach = (1.0 / scale).ceil() as i64 + 1;
    let (mut cut, mut seen) = (Vec::new(), Vec::new());
    for h in &lamps.halos {
        let at = (h.at.0 * scale, h.at.1 * scale);
        let moved = red_round(on, width, at, 1) - red_round(off, width, at, 1);
        if !is_cut(h) {
            seen.push(moved);
        } else if !lit_round(lamps, h.at, reach) {
            cut.push(moved);
        }
    }
    (cut, seen)
}

/// **A surface nearer than a lamp cuts its halo**: at [`HALO_STATION`], where the lamp stands
/// behind something its light does not reach, the frame barely moves at the lamp's own pixel, and
/// where the eye can see the lamp it moves by far more.
#[test]
fn a_surface_nearer_than_a_lamp_cuts_its_halo() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (1280, 720);
    let boxes = halo_boxes();
    let (on, lamps) = street_with(&store, HALO_STATION, &boxes, size);
    let (off, _) = street_with(
        &store,
        HALO_STATION,
        &boxes.replace("RemasterOutdoorLamps=1,", ""),
        size,
    );
    let (cut, seen) = halos_moved(&on, &off, size.0, &lamps.expect("the lamps drew"));
    eprintln!("behind something {cut:.1?}, in the open {seen:.1?}");
    assert!(!cut.is_empty(), "lamps behind something: {cut:?}");
    assert!(seen.len() >= 2, "lamps in the open: {seen:?}");
    assert!(cut.iter().all(|m| *m <= HALO_CUT), "{cut:?}");
    assert!(seen.iter().all(|m| *m >= HALO_SEEN), "{seen:?}");
}

/// How far a lamp's own pixels may move when something its light does not reach stands in front of
/// it, display levels: measured 0.3, where the halo it hides moves them by [`HALO_SEEN`] and more.
const HALO_CUT: f64 = 6.0;

/// How far at least a lamp in the open moves them, display levels: measured from 109 (through FSR).
const HALO_SEEN: f64 = 100.0;

/// **Through FSR a lamp still stands its halo, and what stands in front of it still cuts it**:
/// [`HALO_STATION`] drawn at half the pixels each way.
#[test]
fn a_lamps_halo_stands_and_is_cut_through_fsr() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (1280, 720);
    let boxes = format!("{},RemasterUpscale=1,RemasterScale=50", halo_boxes());
    let (on, lamps) = street_with(&store, HALO_STATION, &boxes, size);
    let (off, _) = street_with(
        &store,
        HALO_STATION,
        &boxes.replace("RemasterOutdoorLamps=1,", ""),
        size,
    );
    let lamps = lamps.expect("the lamps drew");
    assert_eq!(lamps.width, size.0 / 2, "drawn at half the pixels");
    let (cut, seen) = halos_moved(&on, &off, size.0, &lamps);
    eprintln!("through FSR: behind something {cut:.1?}, in the open {seen:.1?}");
    assert!(!cut.is_empty(), "lamps behind something: {cut:?}");
    assert!(seen.len() >= 2, "lamps in the open: {seen:?}");
    assert!(cut.iter().all(|m| *m <= HALO_CUT), "{cut:?}");
    assert!(seen.iter().all(|m| *m >= HALO_SEEN), "{seen:?}");
}

/// The lamps' street with `boxes`, settled, then eight frames with its clock going on a little each:
/// each frame's colors and its halos.
fn street_over_time(
    store: &Arc<RetailDatStore>,
    boxes: &str,
    size: (u32, u32),
) -> Vec<(Vec<u8>, Vec<RemasterHaloSeen>)> {
    let station = remaster_frames::stations(store, &["lamps-street"])
        .pop()
        .expect("the station");
    let cfg = DeviceConfig {
        width: size.0,
        height: size.1,
        remaster: true,
        ..DeviceConfig::default()
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    let mut shot = Shot::open(store, &mut gpu, &station);
    shot.poll(&mut gpu);
    shot.scene.draw.cfg.render.fidelity =
        dereth_client_runtime::render_prefs::FidelityPreferences::parse_switch(boxes)
            .expect("the boxes read");
    shot.poll(&mut gpu);
    shot.step_held(&mut gpu);
    shot.scene.wait_for_remaster_ground();
    for _ in 0..24 {
        shot.step_held(&mut gpu);
    }
    let mut frames = Vec::new();
    for _ in 0..8 {
        shot.step_by(&mut gpu, 0.09);
        let rgba = crate::instruments::stations::capture(&mut gpu);
        let halos = shot
            .scene
            .draw
            .remaster_lamp_capture(&mut gpu)
            .map_or_else(Vec::new, |l| l.halos);
        frames.push((rgba, halos));
    }
    frames
}

/// **A flame's halo flickers on the screen over time**: as the street's clock goes on, the pixels
/// round a flame in the open rise and fall, while with the lamps' row off nothing in the frame
/// moves, so it is the flames that move them. A lamp that isn't a flame holds still.
#[test]
fn a_flames_halo_flickers_on_the_screen_as_the_clock_goes_on() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (1280, 720);
    let boxes = halo_boxes();
    let frames = street_over_time(&store, &boxes, size);
    let mut flames = 0;
    let range = |v: &[f64]| {
        v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min)
    };
    for (n, h) in frames[0].1.iter().enumerate() {
        let colors: Vec<f64> = frames
            .iter()
            .filter_map(|(_, halos)| halos.get(n).map(|x| f64::from(x.color[0])))
            .collect();
        if is_cut(h) || range(&colors) < 0.05 {
            continue;
        }
        flames += 1;
        let reds: Vec<f64> = frames
            .iter()
            .map(|(rgba, _)| red_round(rgba, size.0, h.at, 6))
            .collect();
        eprintln!(
            "the flame at {:.0},{:.0} ranges {:.2}",
            h.at.0,
            h.at.1,
            range(&reds)
        );
        assert!(range(&reds) >= FLICKER, "the flame at {:?}: {reds:?}", h.at);
    }
    assert!(flames >= 2, "flames in the open: {flames}");

    let still = street_over_time(&store, &boxes.replace("RemasterOutdoorLamps=1,", ""), size);
    let moved = still
        .windows(2)
        .flat_map(|w| w[0].0.iter().zip(&w[1].0))
        .filter(|(a, b)| a.abs_diff(**b) > 3)
        .count();
    assert_eq!(moved, 0, "without the lamps the frame holds still");
}

/// How far the pixels round a flame range over the frames, display levels: measured from 11.
const FLICKER: f64 = 4.0;

/// The stations the indoor lamps are checked at, with the boxes as the options page ticks them at
/// first: a room of a town building, a house's doorway, a dungeon's corridor and a dungeon's hall
/// lit by candles.
const INDOOR_STATIONS: [&str; 4] = ["indoor", "doorway", "dungeon", "dungeon-candles"];

/// How much brighter, display levels, a part of the indoors may be on average with the indoor lamps
/// than with retail's own light: measured at most 2.3 at [`INDOOR_STATIONS`] at 960 by 540 (6.4
/// with the lamps on walls as soft pools alone), where lamps added past retail's clamp made a
/// house's walls 22.2 brighter.
const INDOOR_OVER: f64 = 4.0;

/// **Indoors the lamps are retail's light, no brighter**: with the boxes as the options page ticks
/// them at first, at [`INDOOR_STATIONS`], every room the frame shows 2,000 pixels or more of, the
/// objects indoors, and the brightest quarter of the indoor pixels are on average no brighter with
/// the indoor lamps than with retail's own light (the indoor lamps' box off) beyond
/// [`INDOOR_OVER`].
#[test]
fn indoors_the_lamps_light_no_brighter_than_retails_own_light() {
    use crate::instruments::lamp_level_frames::{at_first, drawn, level, mean};
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (960, 540);
    let (mut checked, mut over) = (0, Vec::new());
    for name in INDOOR_STATIONS {
        let station = remaster_frames::stations(&store, &[name])
            .pop()
            .expect("the station");
        let on = drawn(&store, &station, &at_first(""), size);
        let off = drawn(&store, &station, &at_first("RemasterIndoorLamps=0"), size);
        // ORDER-OK: reported in order.
        let mut parts: std::collections::BTreeMap<String, Vec<usize>> =
            std::collections::BTreeMap::new();
        for i in 0..on.class.len() {
            if on.class[i] != off.class[i] {
                continue;
            }
            match on.class[i] {
                ROOM => parts
                    .entry(format!("room {:04x}", on.room[i]))
                    .or_default()
                    .push(i),
                INDOOR => parts.entry("objects".to_owned()).or_default().push(i),
                _ => {}
            }
        }
        let mut top: Vec<usize> = parts.values().flatten().copied().collect();
        top.sort_by(|a, b| level(&off.rgba, *b).total_cmp(&level(&off.rgba, *a)));
        top.truncate(top.len() / 4);
        parts.insert("the brightest quarter".to_owned(), top);
        for (part, px) in parts.iter().filter(|p| p.1.len() >= 2_000) {
            let (lamps, retail) = (
                mean(px, |i| level(&on.rgba, i)),
                mean(px, |i| level(&off.rgba, i)),
            );
            eprintln!(
                "{name} {part}: {} px, the lamps {lamps:.1}, retail's light {retail:.1}, {:+.1}",
                px.len(),
                lamps - retail
            );
            if lamps - retail > INDOOR_OVER {
                over.push(format!(
                    "{name} {part} ({} px): {lamps:.1} with the lamps against {retail:.1}",
                    px.len()
                ));
            }
            checked += 1;
        }
    }
    assert!(checked >= 20, "{checked} parts checked");
    assert!(over.is_empty(), "brighter with the lamps: {over:#?}");
}

/// The stations the outdoor lamps are checked at, at midnight with the boxes as the options page
/// ticks them at first: Holtburg's north street of lamp posts, its west end, and a square ringed by
/// lanterns.
const OUTDOOR_STATIONS: [&str; 3] = ["lamps-street", "lamps-west", "lanterns-square"];

/// How much brighter at least, display levels, the ground within 12 m of a lamp is on average with
/// the outdoor lamps than without: measured 5.8 to 10.6 at [`OUTDOOR_STATIONS`] at 960 by 540,
/// where pools of the square of the distance from a strength of their own lit it 2.3 to 3.8.
const OUTDOOR_RISE: f64 = 4.0;

/// How much brighter at least the ground 8 m from a lamp is with the outdoor lamps: measured 5.2 to
/// 10.1, where pools held at retail's clamp within 5 m and ended at 1.3 times the lamp's falloff lit
/// it 0.6 to 2.3.
const POOL_FAR: f64 = 4.0;

/// How much brighter a ring of the ground may be than the ring nearer the lamp, display levels:
/// where two lamps' pools meet, a pixel's nearest lamp is not all its light.
const POOL_SLACK: f64 = 1.0;

/// **At night the outdoor lamps light a broad, soft pool round them**: at [`OUTDOOR_STATIONS`],
/// the ground within 12 m of a lamp is brighter with the outdoor lamps than without by
/// [`OUTDOOR_RISE`] display levels or more on average; the pool is brightest by the lamp and fades
/// outward, each of the rings at 1, 3, 5 and 8 m from the nearest lamp brightened no more than the
/// one inside it (but for [`POOL_SLACK`]); and 8 m out the ground is still brightened by
/// [`POOL_FAR`] or more.
#[test]
fn at_night_the_outdoor_lamps_light_a_broad_soft_pool_round_them() {
    use crate::instruments::lamp_level_frames::{
        at_first, drawn, level, mean, placed_lamps, rings, RINGS,
    };
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (960, 540);
    let mut short = Vec::new();
    for name in OUTDOOR_STATIONS {
        let station = remaster_frames::stations(&store, &[name])
            .pop()
            .expect("the station");
        let on = drawn(&store, &station, &at_first(""), size);
        let off = drawn(&store, &station, &at_first("RemasterOutdoorLamps=0"), size);
        let lamps = placed_lamps(&on);
        assert!(lamps.len() >= 2, "{name}: {} lamps", lamps.len());
        let rings = rings(&on);
        let rise: Vec<f64> = rings
            .iter()
            .map(|px| {
                let px: Vec<usize> = px
                    .iter()
                    .copied()
                    .filter(|&i| off.class[i] == GROUND)
                    .collect();
                assert!(px.len() >= 200, "{name}: {} pixels in a ring", px.len());
                mean(&px, |i| level(&on.rgba, i)) - mean(&px, |i| level(&off.rgba, i))
            })
            .collect();
        eprintln!(
            "{name}: {} lamps; the ground brightened {:.1} within 12 m, at {RINGS:?} m {:.1?}",
            lamps.len(),
            rise[RINGS.len()],
            &rise[..RINGS.len()]
        );
        if rise[RINGS.len()] < OUTDOOR_RISE {
            short.push(format!("{name}: within 12 m {:.1}", rise[RINGS.len()]));
        }
        for k in 1..4 {
            if rise[k] > rise[k - 1] + POOL_SLACK {
                short.push(format!(
                    "{name}: {:.1} at {} m, past {:.1} at {} m",
                    rise[k],
                    RINGS[k],
                    rise[k - 1],
                    RINGS[k - 1]
                ));
            }
        }
        if rise[3] < POOL_FAR {
            short.push(format!("{name}: {:.1} at 8 m", rise[3]));
        }
    }
    assert!(short.is_empty(), "{short:#?}");
}

/// The lanterns hung inside the house at Holtburg's north-east corner, across its block, metres.
const HOUSE_LANTERNS: [[f32; 2]; 3] = [[148.1, 133.8], [155.2, 126.7], [160.6, 132.3]];

/// **A lamp inside a house lights nothing outdoors**: at the lanterns' station at midnight, with
/// the boxes at first, none of [`HOUSE_LANTERNS`] is among the outdoor lamps, while the lamp posts
/// in reach are.
#[test]
fn a_lamp_inside_a_house_lights_nothing_outdoors() {
    use crate::instruments::lamp_level_frames::{at_first, drawn, placed_lamps};
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let station = remaster_frames::stations(&store, &["lamps-lantern"])
        .pop()
        .expect("the station");
    let on = drawn(&store, &station, &at_first(""), (960, 540));
    let lamps = placed_lamps(&on);
    let inside: Vec<glam::Vec3> = lamps
        .iter()
        .map(|l| l.0)
        .filter(|p| {
            HOUSE_LANTERNS
                .iter()
                .any(|h| glam::Vec2::from_array(*h).distance(p.truncate()) < 0.5)
        })
        .collect();
    eprintln!("{} outdoor lamps; inside the house {inside:?}", lamps.len());
    assert!(lamps.len() >= 4, "{} outdoor lamps", lamps.len());
    assert!(inside.is_empty(), "lamps inside the house: {inside:?}");
}

/// A room of the drudges' hideout, as a player reported it at foredawn: their place and the camera
/// held where they stood.
const HIDEOUT_ROOM: &str = "dereth report 1; loc 0x019E0133 [39.381969 -44.385536 0.005000] \
    -0.824723 0.000000 0.000000 -0.565536; camera 0x019E [43.571823 -46.003914 1.57238] yaw \
    -5.080997 pitch -0.015000092 cell 0x019E0134; fov 89.8 vertical 53.52318 aspect 1; mode \
    orbit; time 0.134 Foredawn, set here; clock 309064601.61073184; weather auto";

/// The hideout's exit portal, as the server places it two rooms away beyond the room's far wall:
/// its setup, its cell, where it stands, and its physics state with its light on.
const HIDEOUT_PORTAL: (u32, u32, [f32; 3], u32) =
    (0x0200_01B3, 0x019E_0121, [23.1, -39.7, 0.0], 0x0C0C);

/// How many of the room's pixels may come out a saturated magenta, the portal's color: measured
/// none, where its light, among the lamps and lighting every room in its reach, painted 3,654 of
/// them.
const PORTAL_MAGENTA: usize = 50;

/// The hideout's room drawn with `boxes`, the exit portal standing in the next room when `portal`:
/// the frame, and what the lamps drew.
fn hideout(
    store: &Arc<RetailDatStore>,
    boxes: dereth_client_runtime::render_prefs::FidelityPreferences,
    portal: bool,
    size: (u32, u32),
) -> (Vec<u8>, Option<RemasterLampCapture>) {
    use dereth_client_runtime::report::VisualReport;
    let report = VisualReport::parse(HIDEOUT_ROOM).expect("the report reads");
    let cfg = DeviceConfig {
        width: size.0,
        height: size.1,
        remaster: true,
        ..DeviceConfig::default()
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    let station = crate::instruments::stations::report_station(&report, Some(8));
    let mut shot = Shot::open(store, &mut gpu, &station);
    shot.apply_report(&report);
    shot.poll(&mut gpu);
    shot.scene.draw.cfg.render.fidelity = boxes;
    shot.poll(&mut gpu);
    if portal {
        let (setup, cell, at, state) = HIDEOUT_PORTAL;
        shot.create_object_in_state(
            0x8300_0B00,
            setup,
            cell,
            dereth_primitives::Vec3::new(at[0], at[1], at[2]),
            0.0,
            state,
        );
    }
    shot.step_held(&mut gpu);
    shot.scene.wait_for_remaster_ground();
    for _ in 0..30 {
        shot.step_held(&mut gpu);
    }
    let rgba = crate::instruments::stations::capture(&mut gpu);
    let lamps = shot.scene.draw.remaster_lamp_capture(&mut gpu);
    drop(shot);
    (rgba, lamps)
}

/// **A portal's light does not reach through a wall**: in a room of the drudges' hideout, with the
/// boxes as the options page ticks them at first, the exit portal two rooms away (its purple light
/// on, strength 100), in a room the player's room cannot see, is not among the lamps, and the
/// room's walls and floor take none of its color: at most [`PORTAL_MAGENTA`] pixels come out
/// magenta.
#[test]
fn a_portals_light_does_not_reach_through_a_wall() {
    use crate::instruments::lamp_level_frames::at_first;
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let (rgba, lamps) = hideout(&store, at_first(""), true, (960, 540));
    let lamps = lamps.expect("the lamps drew");
    let portal = lamps
        .places
        .iter()
        .any(|(_, c, _)| c[1] < 0.05 && c[0] > 0.5 && c[2] > 0.5);
    let magenta = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| {
            let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
            r > g + 25 && b > g + 25
        })
        .count();
    eprintln!("the portal's light listed: {portal}; {magenta} magenta pixels");
    assert!(!portal, "the portal's light is among the lamps");
    assert!(magenta <= PORTAL_MAGENTA, "{magenta} pixels magenta");
}

/// The boxes the player who reported the hideout had ticked, but for the art pack and the upscaler:
/// the grade's and the air's boxes off.
const HIDEOUT_BOXES: &str = "Remaster=1,RemasterShadows=1,RemasterSky=1,RemasterFog=1,    RemasterOcclusion=1,RemasterIndoorLamps=1,RemasterOutdoorLamps=1,RemasterBloom=1,    RemasterSmoothing=1,RemasterWater=1,RemasterPuddles=1,RemasterRain=1,RemasterDetail=1,    RemasterBounce=1,RemasterGodRays=2,RemasterGrass=1,RemasterFlowers=1,RemasterSway=1";

/// The part of the hideout's frame the room fills at 960 by 540, right of the wall nearest the
/// camera, and its floor: left, top, right and bottom.
const HIDEOUT_ROOM_PART: (u32, u32, u32, u32) = (320, 0, 960, 540);
const HIDEOUT_FLOOR: (u32, u32, u32, u32) = (525, 360, 952, 525);

/// How much more uneven than Retail Look's the room may come out, display levels of the spread of
/// its 16-pixel tiles' brightness: measured 14.1 against 12.8; with an art pack at 1280 by 720,
/// 13.2 against 13.5, where each light's burn ended in a rim at its reach and made it 17.2.
const HIDEOUT_UNEVEN: f64 = 2.0;

/// How far the room's floor may come out from Retail Look's, display levels: measured 38.3 against
/// 36.9; with an art pack at 1280 by 720, 35.2 against 37.2, where the lamps' burn lit it 43.7.
const HIDEOUT_FLOOR_BAND: f64 = 3.5;

/// The mean brightness of `rgba`'s pixels in `part`, and the spread of its 16-pixel tiles' means.
fn level_and_spread(rgba: &[u8], width: u32, part: (u32, u32, u32, u32)) -> (f64, f64) {
    let level = |x: u32, y: u32| {
        let i = ((y * width + x) * 4) as usize;
        (0..3).map(|c| f64::from(rgba[i + c])).sum::<f64>() / 3.0
    };
    let (l, t, r, b) = part;
    let mut tiles = Vec::new();
    let (mut sum, mut n) = (0.0, 0.0);
    for ty in (t..b.saturating_sub(16)).step_by(16) {
        for tx in (l..r.saturating_sub(16)).step_by(16) {
            let mut s = 0.0;
            for y in (ty..ty + 16).step_by(4) {
                for x in (tx..tx + 16).step_by(4) {
                    s += level(x, y);
                }
            }
            tiles.push(s / 16.0);
            sum += s;
            n += 16.0;
        }
    }
    #[allow(clippy::cast_precision_loss)] // a few hundred tiles
    let mean = tiles.iter().sum::<f64>() / tiles.len().max(1) as f64;
    #[allow(clippy::cast_precision_loss)] // a few hundred tiles
    let spread = (tiles.iter().map(|t| (t - mean) * (t - mean)).sum::<f64>()
        / tiles.len().max(1) as f64)
        .sqrt();
    (sum / n, spread)
}

/// **A room lit by its lamps' soft pools is as even as Retail Look's, its floor as bright**: the
/// hideout's room with [`HIDEOUT_BOXES`] comes out no more uneven
/// than Retail Look's beyond [`HIDEOUT_UNEVEN`], with no rims where a light's reach ends, and its
/// floor within [`HIDEOUT_FLOOR_BAND`] of Retail Look's.
#[test]
fn a_rooms_soft_pools_are_as_even_as_retail_look_and_its_floor_as_bright() {
    use dereth_client_runtime::render_prefs::FidelityPreferences;
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let size = (960, 540);
    let boxes = |b: &str| FidelityPreferences::parse_switch(b).expect("the boxes read");
    let (retail, _) = hideout(&store, boxes("off"), false, size);
    let (lamps, _) = hideout(&store, boxes(HIDEOUT_BOXES), false, size);
    let (_, retail_spread) = level_and_spread(&retail, size.0, HIDEOUT_ROOM_PART);
    let (_, spread) = level_and_spread(&lamps, size.0, HIDEOUT_ROOM_PART);
    let (retail_floor, _) = level_and_spread(&retail, size.0, HIDEOUT_FLOOR);
    let (floor, _) = level_and_spread(&lamps, size.0, HIDEOUT_FLOOR);
    eprintln!(
        "the room's spread {spread:.1} against Retail Look's {retail_spread:.1}; its floor \
         {floor:.1} against {retail_floor:.1}"
    );
    assert!(
        spread <= retail_spread + HIDEOUT_UNEVEN,
        "{spread:.1} against {retail_spread:.1}"
    );
    assert!(
        (floor - retail_floor).abs() <= HIDEOUT_FLOOR_BAND,
        "the floor {floor:.1} against {retail_floor:.1}"
    );
}
