//! The view on ultrawide screens, drawn: a 32:9 frame holds the 16:9 frame unchanged in its
//! middle and more of the world at each side; nothing the world has there is missing, checked
//! against frames drawn with the camera turned to look at each side; and a click on an object at
//! the side of the frame finds that object.
//!
//! Each check runs in Retail Look, and the pictures' ones in the remaster too with every pass past
//! retail's own light off, so no pass smears a pixel over its neighbors. Pictures are matched by
//! where their pixels are in the world: a pixel's place comes from its depth and the frame's own
//! view and projection, and the other frame's from its own, so the two may be drawn at any angle.
//!
//! Fixture: the retail dats (`DERETH_TEST_DAT_DIR`) and a hardware Vulkan 1.3 device.

#![cfg(all(gpu, feature = "remaster"))]

use std::sync::Arc;

use dereth_dat::RetailDatStore;
use dereth_primitives::num::math;
use dereth_primitives::{ObjectId, Vec3};
use dereth_render::camera::projection;
use dereth_render::device::{DeviceConfig, Gpu};
use dereth_render::vulkan::world_hook::Untouched;
use dereth_scene::world_scene::{RemasterSettings, SceneReads};
use glam::{Mat4, Vec4};

use crate::instruments::stations::{self, Clock, Place, Shot, Station};

/// The usual frame, and as tall an ultrawide one at 21:9 (3440x1440 halved) and at 32:9.
const USUAL: (u32, u32) = (1280, 720);
const WIDE: (u32, u32) = (1720, 720);
const WIDEST: (u32, u32) = (2560, 720);

/// The human body, and the motion table that stands it.
const BODY: (u32, Option<u32>) = (0x0200_0001, Some(0x0900_0001));

/// Which renderer draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Retail,
    Remaster,
}

/// The town, a house's doorway from inside, a room, a shop's windows, and a dungeon's hall with
/// doorways into the rooms beyond.
fn places(store: &RetailDatStore) -> Vec<Station> {
    let all: Vec<Station> = stations::stations(store)
        .into_iter()
        .chain(stations::close_stations(store))
        .collect();
    let mut out: Vec<Station> = ["holtburg", "doorway", "indoor", "shop-north", "dungeon"]
        .iter()
        .map(|n| {
            all.iter()
                .find(|s| s.name == *n)
                .expect("a station")
                .clone()
        })
        .collect();
    // A room of the Drudge Hideout, from its middle, facing the corner between its north and east
    // doorways, and with the back to a wall, the camera held close to it.
    let hideout = |name, x, y, yaw| Station {
        name,
        why: "a dungeon's room with doorways into other rooms at the sides of a wide frame",
        place: Place::Body {
            cell: 0x019E_0114,
            origin: Vec3::new(x, y, 0.0),
            yaw,
        },
        clock: Clock::Sunny(0.5),
        weather: false,
        land_radius: 3,
    };
    out.extend([
        hideout("dungeon-doorways", 10.0, -40.0, -45.0),
        hideout("dungeon-back-to-the-south-wall", 10.0, -44.4, 0.0),
        hideout("dungeon-back-to-the-west-wall", 5.6, -40.0, -90.0),
    ]);
    out
}

/// A station open on a device of its own, its camera held where it settled.
struct Open {
    gpu: Gpu,
    shot: Shot,
    look: Look,
    size: (u32, u32),
    camera: (Vec3, f32, f32),
}

/// One frame: its picture, its depths, and how its pixels map to the world.
struct Drawn {
    size: (u32, u32),
    rgba: Vec<u8>,
    depth: Vec<f32>,
    /// From the world, up along the second axis, to the view's clip space.
    clip: Mat4,
    /// Where it was drawn from, in the same space.
    eye: glam::Vec3,
}

impl Open {
    fn new(store: &Arc<RetailDatStore>, station: &Station, look: Look, size: (u32, u32)) -> Self {
        let cfg = DeviceConfig {
            width: size.0,
            height: size.1,
            remaster: true,
            ..DeviceConfig::default()
        };
        let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
        let mut shot = Shot::open(store, &mut gpu, station);
        shot.poll(&mut gpu);
        match look {
            Look::Retail => gpu
                .install_world_hook(Box::new(Untouched::default()))
                .expect("installs"),
            Look::Remaster => {
                shot.scene
                    .draw
                    .set_remaster(true, store, &mut gpu)
                    .expect("the remaster starts");
                shot.scene
                    .draw
                    .set_remaster_settings(RemasterSettings::off(), &mut gpu);
            }
        }
        for k in 0..6 {
            shot.step(&mut gpu);
            if k == 0 {
                shot.scene.wait_for_remaster_ground();
            }
        }
        let c = &shot.scene.camera;
        let camera = (c.position, c.yaw, c.pitch);
        Self {
            gpu,
            shot,
            look,
            size,
            camera,
        }
    }

    /// The frame with the camera turned `turn` radians from where it settled, the world's clock
    /// held.
    fn draw(&mut self, turn: f32) -> Drawn {
        let (at, yaw, pitch) = self.camera;
        self.shot.hold_camera(at, yaw + turn, pitch);
        // The second frame draws what the first one loaded for the turned camera.
        for _ in 0..3 {
            self.shot.step_held(&mut self.gpu);
        }
        let rgba = stations::capture(&mut self.gpu);
        let depth = match self.look {
            Look::Retail => self.gpu.capture_depth().expect("the depth"),
            Look::Remaster => {
                let c = self
                    .shot
                    .scene
                    .draw
                    .remaster_capture(&mut self.gpu)
                    .expect("the remaster drew");
                assert_eq!(
                    (c.x, c.y, c.width, c.height),
                    (0, 0, self.size.0, self.size.1)
                );
                c.depth
            }
        };
        let view = self.shot.scene.view_params(self.size.0, self.size.1);
        Drawn {
            size: self.size,
            rgba,
            depth,
            clip: projection(&view) * view.view,
            eye: glam::Vec3::new(at.x, at.z, at.y),
        }
    }
}

impl Drawn {
    fn index(&self, x: u32, y: u32) -> usize {
        (y * self.size.0 + x) as usize
    }

    /// Where in the world the pixel `(x, y)` is, from its depth.
    fn place(&self, back: &Mat4, x: u32, y: u32) -> glam::Vec3 {
        #[allow(clippy::cast_precision_loss)] // a frame's pixels
        let (px, py, w, h) = (
            x as f32 + 0.5,
            y as f32 + 0.5,
            self.size.0 as f32,
            self.size.1 as f32,
        );
        let d = self.depth[self.index(x, y)];
        let p = *back * Vec4::new(px / w * 2.0 - 1.0, 1.0 - py / h * 2.0, d, 1.0);
        p.truncate() / p.w
    }

    /// The pixel the world's `p` falls on, at least `margin` pixels inside the frame.
    fn pixel(&self, p: glam::Vec3, margin: f32) -> Option<(u32, u32)> {
        let q = self.clip * p.extend(1.0);
        if q.w <= 0.1 {
            return None;
        }
        #[allow(clippy::cast_precision_loss)] // a frame's pixels
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let (x, y) = ((q.x / q.w + 1.0) * 0.5 * w, (1.0 - q.y / q.w) * 0.5 * h);
        let inside = x >= margin && y >= margin && x < w - margin && y < h - margin;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // LINT-OK: inside the frame
        inside.then_some((x as u32, y as u32))
    }
}

/// How the pixels of `side`, a frame looking at one side, are found in `wide`: of those `wide`
/// has in its view past the middle `usual` pixels, how many there are, and how many `wide` draws
/// something clearly farther at, or nothing: what stands there is missing from it.
fn missing_from(wide: &Drawn, side: &Drawn, usual: u32) -> (usize, usize) {
    let (back, wide_back) = (side.clip.inverse(), wide.clip.inverse());
    let edge = (wide.size.0 - usual) / 2;
    let (mut shared, mut missing) = (0, 0);
    for y in 0..side.size.1 {
        for x in 0..side.size.0 {
            if side.depth[side.index(x, y)] >= 1.0 {
                continue;
            }
            let p = side.place(&back, x, y);
            let Some((u, v)) = wide.pixel(p, 3.0) else {
                continue;
            };
            if u >= edge && u < wide.size.0 - edge {
                continue;
            }
            shared += 1;
            // The nearest thing drawn within two pixels, so an outline a pixel off is no fault.
            let near = (v - 2..=v + 2)
                .flat_map(|v| (u - 2..=u + 2).map(move |u| (u, v)))
                .filter(|&(u, v)| wide.depth[wide.index(u, v)] < 1.0)
                .map(|(u, v)| (wide.place(&wide_back, u, v) - wide.eye).length())
                .fold(f32::INFINITY, f32::min);
            let d = (p - side.eye).length();
            missing += usize::from(near > d * 1.03 + 0.1);
        }
    }
    (shared, missing)
}

/// The pixels whose largest channel differs by more than `levels` between the middle of `wide`
/// and the whole of `usual`.
fn middle_apart(wide: &Drawn, usual: &Drawn, levels: u8) -> usize {
    let edge = (wide.size.0 - usual.size.0) / 2;
    let mut apart = 0;
    for y in 0..usual.size.1 {
        for x in 0..usual.size.0 {
            let (a, b) = (usual.index(x, y) * 4, wide.index(x + edge, y) * 4);
            apart +=
                usize::from((0..3).any(|k| usual.rgba[a + k].abs_diff(wide.rgba[b + k]) > levels));
        }
    }
    apart
}

fn share(part: usize, whole: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)] // a frame's pixels
    let s = part as f64 / whole.max(1) as f64;
    s
}

/// Drawn at 32:9, each place's frame has the 16:9 frame in its middle, and at each side everything
/// a camera turned to look there sees: outdoors, through a house's doorway and windows, and
/// through a dungeon's doorways.
///
/// Behaviour: rendering.ultrawide.nothing-is-missing-from-the-sides
#[test]
fn an_ultrawide_view_is_the_16_9_view_with_everything_that_stands_at_its_sides() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let mut seen_at_the_sides = 0;
    for station in places(&store) {
        for look in [Look::Retail, Look::Remaster] {
            let at = format!("{} {look:?}", station.name);
            let mut usual = Open::new(&store, &station, look, USUAL);
            let mut wide = Open::new(&store, &station, look, WIDEST);
            wide.camera = usual.camera;
            let (whole, on) = (usual.draw(0.0), wide.draw(0.0));
            let pixels = (USUAL.0 * USUAL.1) as usize;
            let apart = share(middle_apart(&on, &whole, 8), pixels);
            println!("{at}: {:.3}% of the middle apart", apart * 100.0);
            assert!(apart < 0.005, "{at}: {:.2}% of the middle", apart * 100.0);
            // Underground every line of sight ends at a wall, but for a pixel here and there
            // where two walls' triangles meet.
            if station.name.starts_with("dungeon") {
                let empty = |f: &Drawn| f.depth.iter().filter(|d| **d >= 1.0).count();
                println!(
                    "{at}: {} pixels empty, {} at 16:9",
                    empty(&on),
                    empty(&whole)
                );
                assert!(empty(&on) < 20, "{at}: {} pixels are empty", empty(&on));
            }
            for turn in [0.75f32, -0.75] {
                let side = usual.draw(turn);
                let (shared, missing) = missing_from(&on, &side, USUAL.0);
                println!("{at} turned {turn}: {missing} of {shared} pixels missing");
                assert!(
                    share(missing, shared) < 0.002,
                    "{at} turned {turn}: {missing} of {shared} pixels are not in the wide view"
                );
                seen_at_the_sides += shared;
            }
        }
    }
    assert!(seen_at_the_sides > 1_000_000, "{seen_at_the_sides}");
}

/// Bodies stand at the far left and right, out of a 16:9 view, and a click on any pixel the frame
/// drew one at finds it, at 21:9 and at 32:9.
///
/// Behaviour: selection.pick.a-click-at-the-side-of-an-ultrawide-view-finds-what-is-drawn-there
#[test]
fn a_click_at_the_side_of_an_ultrawide_view_finds_the_body_drawn_there() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let station = stations::stations(&store)
        .into_iter()
        .find(|s| s.name == "holtburg")
        .expect("the town");
    let Place::Free {
        block, x, y, yaw, ..
    } = station.place
    else {
        panic!("the town is seen from a free camera");
    };
    // The angles from straight ahead, degrees, that a 16:9 window (84 across) does not show.
    for (size, angles) in [(WIDE, [46.0f32, -46.0]), (WIDEST, [57.0, -57.0])] {
        let mut open = Open::new(&store, &station, Look::Retail, size);
        let empty = open.draw(0.0);
        for (k, angle) in (0u32..).zip(angles) {
            let id = 0x8300_0100 + k;
            let a = yaw + angle.to_radians();
            let to = (x - math::sinf(a) * 7.0, y + math::cosf(a) * 7.0);
            open.shot
                .create_object(id, BODY, block, to, a.to_degrees() + 180.0);
        }
        for _ in 0..4 {
            open.shot.step(&mut open.gpu);
        }
        let with = open.draw(0.0);
        let mut clicked = [0u32; 2];
        // Pixels a body drew at, in from its outline.
        let drew = |x: u32, y: u32| {
            let i = with.index(x, y);
            with.depth[i] < empty.depth[i] - 1e-5
        };
        for y in (4..size.1 - 4).step_by(6) {
            for x in (4..size.0 - 4).step_by(6) {
                let inside = [(0, 0), (3, 0), (0, 3), (6, 3), (3, 6)]
                    .iter()
                    .all(|(dx, dy)| drew(x + dx - 3, y + dy - 3));
                if !inside {
                    continue;
                }
                // The left body stands at the angle turned left, which is the first.
                let k = usize::from(x > size.0 / 2);
                #[allow(clippy::cast_possible_wrap)] // LINT-OK: a frame's pixels
                let found = open.shot.click((x as i32, y as i32), size);
                assert_eq!(
                    found,
                    ObjectId(0x8300_0100 + u32::try_from(k).unwrap()),
                    "{size:?}: a click at ({x}, {y})"
                );
                clicked[k] += 1;
            }
        }
        println!("{size:?}: {clicked:?} clicks found the bodies");
        assert!(clicked.iter().all(|n| *n > 20), "{size:?}: {clicked:?}");
    }
}
