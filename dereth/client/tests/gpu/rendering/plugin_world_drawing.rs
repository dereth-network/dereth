//! A plugin's batch of world drawing, drawn after the world as the scene's filled triangles: a
//! translucent triangle blends over what is behind it and leaves the pixels beside it as they
//! were; a ring's band is drawn around its centre and the centre is left as it was; and a
//! triangle behind the ground is hidden by it unless the batch is drawn on top. Every claim is a
//! comparison with the same frame drawn with no batch, so a build that drew no fills fails each.
//! Fixture: the Holtburg landscape from the retail dats (`DERETH_TEST_DAT_DIR`) on the test
//! device, drawn by the scene renderer with no interface, and points placed from the frame's own
//! camera. Fails when the retail dats are absent.

#![cfg(gpu)]

use dereth_client_runtime::scene::SceneConfig;
use dereth_client_runtime::world_state::WorldState;
use dereth_plugin_host::batch::{Batch, BatchRing};
use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};
use dereth_scene::gpu::SceneRenderer;
use dereth_scene::marks::WorldFill;
use glam::{Mat4, Vec3 as Point};

use crate::common::{gpu_lock, test_gpu};

const W: u32 = 640;
const H: u32 = 480;

/// How far a blended pixel may stray from the blend worked out here: the devices round, and
/// dither, differently.
const TOLERANCE: i32 = 8;

const HALF_RED: u32 = 0x80FF_0000;
const GREEN: u32 = 0xFF00_FF00;
const BLUE: u32 = 0xFF00_00FF;

/// The world drawn, its state, and the camera of its frames in the device's order (Y up).
struct Scene {
    r: SceneRenderer,
    ws: Option<WorldState>,
    view_proj: Mat4,
    eye: Point,
    right: Point,
    up: Point,
}

impl Scene {
    /// Holtburg with no scenery and no character, streamed in.
    fn load() -> Self {
        let store = crate::common::dats();
        let mut r = SceneRenderer::on_device(test_gpu(W, H)).expect("a renderer");
        let mut ws = None;
        r.load_world(
            &store,
            SceneConfig {
                character: false,
                scenery_radius: 0,
                time_of_day: Some(0.5),
                ..SceneConfig::default()
            },
            &mut ws,
        )
        .expect("the landscape loads");
        for _ in 0..4 {
            r.stream_world(&store, ws.as_mut()).expect("stream");
        }
        let view = r
            .world()
            .expect("a world")
            .view_params(ws.as_ref().expect("its state"), W, H);
        let view_proj = dereth_render::camera::projection(&view) * view.view;
        let camera = view.view.inverse();
        let mut scene = Self {
            r,
            ws,
            view_proj,
            eye: camera.transform_point3(Point::ZERO),
            right: camera.transform_vector3(Point::X).normalize(),
            up: camera.transform_vector3(Point::Y).normalize(),
        };
        // The white texel the fills are drawn with is uploaded the first frame there are any, so
        // that frame is drawn and dropped before any compared.
        scene.frame(vec![fill(
            &[scene.facing(scene.ahead(W / 2, H / 2, 3.0), 1.0)],
            HALF_RED,
            false,
        )]);
        scene
    }

    /// One frame with `fills`, as BGRA.
    fn frame(&mut self, fills: Vec<WorldFill>) -> Vec<u8> {
        self.r.world_fills = fills;
        self.r.start_frame().expect("begin");
        self.r.draw_scene(self.ws.as_ref()).expect("draw");
        self.r.end_frame().expect("end");
        let (w, h, px) = self.r.capture_bgra().expect("read back");
        assert_eq!((w, h), (W, H));
        px
    }

    /// The point `meters` along the ray through the middle of pixel `(x, y)`.
    #[allow(clippy::cast_precision_loss)]
    fn ahead(&self, x: u32, y: u32, meters: f32) -> Point {
        let nx = (x as f32 + 0.5) / W as f32 * 2.0 - 1.0;
        let ny = 1.0 - (y as f32 + 0.5) / H as f32 * 2.0;
        let inverse = self.view_proj.inverse();
        let near = inverse.project_point3(Point::new(nx, ny, 0.1));
        let far = inverse.project_point3(Point::new(nx, ny, 0.9));
        self.eye + (far - near).normalize() * meters
    }

    /// The pixel `p` is drawn at.
    #[allow(clippy::cast_precision_loss)]
    fn pixel(&self, p: Point) -> (u32, u32) {
        let clip = self.view_proj * p.extend(1.0);
        assert!(clip.w > 0.0, "{p} is behind the camera");
        let (x, y) = (
            (clip.x / clip.w + 1.0) / 2.0 * W as f32,
            (1.0 - clip.y / clip.w) / 2.0 * H as f32,
        );
        assert!(
            (0.0..W as f32).contains(&x) && (0.0..H as f32).contains(&y),
            "{p} is off the frame at ({x}, {y})"
        );
        let whole =
            |v: f32| u32::try_from(dereth_primitives::num::floor_to_i32(v)).expect("on the frame");
        (whole(x), whole(y))
    }

    /// A triangle facing the camera with its centroid at `at`, `size` metres from it to each side.
    fn facing(&self, at: Point, size: f32) -> [Point; 3] {
        [
            at - self.right * size - self.up * size,
            at + self.right * size - self.up * size,
            at + self.up * size * 2.0,
        ]
    }
}

/// A point of the device's order (Y up) in the world's (Z up).
fn world(p: Point) -> [f32; 3] {
    [p.x, p.z, p.y]
}

fn fill(triangles: &[[Point; 3]], color: u32, on_top: bool) -> WorldFill {
    WorldFill {
        vertices: triangles
            .iter()
            .flatten()
            .map(|p| (world(*p), color))
            .collect(),
        on_top,
    }
}

/// The BGRA of pixel `(x, y)`.
fn px(buf: &[u8], (x, y): (u32, u32)) -> [u8; 4] {
    let i = ((y * W + x) * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

/// `color` (0xAARRGGBB) blended over `under` (BGRA) by its own opacity.
fn over(color: u32, under: [u8; 4]) -> [i32; 3] {
    let [a, r, g, b] = color.to_be_bytes().map(i32::from);
    let mix = |top: i32, low: u8| (top * a + i32::from(low) * (255 - a) + 127) / 255;
    [mix(b, under[0]), mix(g, under[1]), mix(r, under[2])]
}

fn assert_near(got: [u8; 4], want: [i32; 3], what: &str) {
    let off = (0..3)
        .map(|i| (i32::from(got[i]) - want[i]).abs())
        .max()
        .unwrap_or(0);
    assert!(
        off <= TOLERANCE,
        "{what}: drew BGR {:?}, the blend is {want:?}",
        &got[..3]
    );
}

/// Behaviour: plugins.overlay.a-plugins-batch-is-drawn-in-the-world-under-every-interface
/// **A translucent filled triangle blends over the world and touches nothing beside it.**
#[test]
fn a_translucent_filled_triangle_blends_over_the_world_and_nowhere_else() {
    let _gpu = gpu_lock();
    let mut s = Scene::load();
    let base = s.frame(Vec::new());
    let at = s.ahead(W / 2, H / 2, 3.0);
    let drawn = s.frame(vec![fill(&[s.facing(at, 1.0)], HALF_RED, false)]);

    let inside = s.pixel(at);
    assert_near(
        px(&drawn, inside),
        over(HALF_RED, px(&base, inside)),
        "the triangle's middle",
    );
    assert_ne!(
        px(&drawn, inside),
        px(&base, inside),
        "the triangle is drawn"
    );
    for corner in [(4, 4), (W - 5, 4), (4, H - 5), (W - 5, H - 5)] {
        assert_eq!(
            px(&drawn, corner),
            px(&base, corner),
            "{corner:?} is beside the triangle and is drawn as it was"
        );
    }
}

/// Behaviour: plugins.overlay.a-plugins-batch-is-drawn-in-the-world-under-every-interface
/// **A ring's band is drawn around its centre, and its centre is left as it was.** The ring is a
/// plugin's batch turned into triangles as the client turns it, lying flat ahead of the camera.
#[test]
fn a_rings_band_is_drawn_around_its_centre_and_not_over_it() {
    let _gpu = gpu_lock();
    let mut s = Scene::load();
    let base = s.frame(Vec::new());
    let centre = s.ahead(W / 2, H * 13 / 20, 15.0);
    let forward = {
        let f = centre - s.eye;
        Point::new(f.x, 0.0, f.z).normalize()
    };
    let at = world(centre);
    let batch = Batch {
        lines: Vec::new(),
        rings: vec![BatchRing {
            at: Position::new(
                CellId(0xA9B4_0001),
                Frame::new(Vec3::new(at[0], at[1], at[2]), Quat::IDENTITY),
            ),
            radius: 4.0,
            width: 2.0,
            height: 0.0,
            color: GREEN,
        }],
        triangles: Vec::new(),
        on_top: true,
    };
    let place = |p: &Position| Some([p.frame.origin.x, p.frame.origin.y, p.frame.origin.z]);
    let drawn = s.frame(vec![WorldFill {
        vertices: batch.triangles(&place),
        on_top: batch.on_top,
    }]);

    let band = s.pixel(centre - forward * 4.0);
    assert_near(
        px(&drawn, band),
        over(GREEN, px(&base, band)),
        "the band nearest the camera",
    );
    let middle = s.pixel(centre);
    assert_eq!(
        px(&drawn, middle),
        px(&base, middle),
        "the ring's centre {middle:?} is inside the band and drawn as it was"
    );
}

/// Behaviour: plugins.overlay.a-plugins-batch-is-drawn-in-the-world-under-every-interface
/// **A triangle behind the ground is hidden by it, and drawn over it on top.** The triangle is
/// far beyond the ground seen low in the frame.
#[test]
fn a_triangle_behind_the_ground_is_hidden_unless_the_batch_is_on_top() {
    let _gpu = gpu_lock();
    let mut s = Scene::load();
    let base = s.frame(Vec::new());
    let cleared = {
        s.r.start_frame().expect("begin");
        s.r.end_frame().expect("end");
        s.r.capture_bgra().expect("read back").2
    };
    let at = s.ahead(W / 2, H * 23 / 25, 500.0);
    let spot = s.pixel(at);
    assert_ne!(
        px(&base, spot),
        px(&cleared, spot),
        "the ground is drawn at {spot:?}, low in the frame"
    );
    let triangle = s.facing(at, 25.0);

    let tested = s.frame(vec![fill(&[triangle], BLUE, false)]);
    assert_eq!(
        px(&tested, spot),
        px(&base, spot),
        "the ground in front hides the triangle"
    );
    let on_top = s.frame(vec![fill(&[triangle], BLUE, true)]);
    assert_near(
        px(&on_top, spot),
        over(BLUE, px(&base, spot)),
        "the triangle on top",
    );
}
