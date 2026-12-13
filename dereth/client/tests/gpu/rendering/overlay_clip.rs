//! The overlay's batches and their clips: a fixed list of batches with no clip records and draws
//! exactly what it did before batches could clip (its frame's digest, on the devices that keep
//! one); the same list clipped to the whole frame draws the same pixels; and a batch clipped to a
//! rectangle leaves every pixel outside it as it was. Plugins' immediate windows are what clip, and
//! one such window's frame, lowered, draws its texture inside its window and nothing outside.
//! Fixture: an offscreen device of the selected backend (`DERETH_TEST_RENDERER`), with nothing
//! but the overlay drawn.
//!
//! Behaviour: none (tooling: the overlay's clip, which only plugin windows of their own drawing
//! ask for)

#![cfg(any(feature = "vulkan", feature = "wgpu", all(windows, feature = "d3d12")))]

use dereth_client_contract::overlay::{
    OverlayDepth, OverlayItem, OverlayMaterial, OverlaySampler, OverlaySpace, OverlayTexture,
    OverlayVertex,
};
use dereth_primitives::{TextureData, TextureFormat, Viewport};
use dereth_render::device::Backend;
use dereth_scene::gpu::SceneRenderer;

use crate::common::{gpu_lock, test_gpu};

const W: u32 = 160;
const H: u32 = 120;

/// The digest of [`list`] drawn with no clip, as the devices recorded it before batches could
/// clip (taken on the commit before them, and the same on every machine): the wgpu device's (`DERETH_TEST_RENDERER=wgpu`) and the Vulkan device's. The Direct3D 12
/// device keeps no digest.
const DIGEST_WGPU: u64 = 0x6a1c_4247_894d_57bd;
const DIGEST_VULKAN: u64 = 0x7f1b_e2ab_83e5_99d9;

fn checker() -> TextureData {
    let mut px = Vec::with_capacity(8 * 8 * 4);
    for y in 0..8u32 {
        for x in 0..8u32 {
            let on = (x + y) % 2 == 0;
            // BGRA
            px.extend(if on {
                [40, 200, 250, 255]
            } else {
                [200, 60, 20, 255]
            });
        }
    }
    TextureData {
        width: 8,
        height: 8,
        format: TextureFormat::Bgra8,
        levels: vec![px],
    }
}

fn ramp() -> TextureData {
    let mut px = Vec::with_capacity(16 * 4 * 4);
    for _ in 0..4u32 {
        for x in 0..16u32 {
            let v = u8::try_from(x * 16).unwrap_or(255);
            px.extend([v, v, v, v]);
        }
    }
    TextureData {
        width: 16,
        height: 4,
        format: TextureFormat::Bgra8,
        levels: vec![px],
    }
}

const A: OverlayTexture = OverlayTexture {
    space: OverlaySpace::Local,
    key: 0x1711_0001,
};
const B: OverlayTexture = OverlayTexture {
    space: OverlaySpace::Local,
    key: 0x1711_0002,
};

/// A quad from `(x0, y0)` to `(x1, y1)` in clip space (y up), as two triangles.
fn quad(x0: f32, y0: f32, x1: f32, y1: f32, color: u32) -> Vec<OverlayVertex> {
    let v = |x: f32, y: f32, u: f32, w: f32| OverlayVertex {
        position: [x, y, 0.0],
        color,
        uv: [u, w],
    };
    vec![
        v(x0, y0, 0.0, 1.0),
        v(x1, y0, 1.0, 1.0),
        v(x1, y1, 1.0, 0.0),
        v(x0, y0, 0.0, 1.0),
        v(x1, y1, 1.0, 0.0),
        v(x0, y1, 0.0, 0.0),
    ]
}

/// The fixed list: an opaque picture, a half-transparent text batch over it, an inverted
/// rectangle, and a linearly sampled picture; each batch clipped to `clip(i)`.
fn list(clip: &dyn Fn(usize) -> Option<Viewport>) -> Vec<OverlayItem> {
    let linear = OverlaySampler {
        point: false,
        wrap_u: false,
        wrap_v: false,
    };
    let batches = [
        (
            OverlayMaterial::Image,
            A,
            OverlaySampler::POINT_CLAMP,
            quad(-0.9, -0.8, 0.2, 0.7, 0xFFFF_FFFF),
        ),
        (
            OverlayMaterial::Text,
            B,
            OverlaySampler::POINT_CLAMP,
            quad(-0.5, -0.5, 0.8, 0.3, 0x80FF_3020),
        ),
        (
            OverlayMaterial::Invert,
            A,
            OverlaySampler::POINT_CLAMP,
            quad(-0.2, -0.9, 0.4, -0.1, 0xFFFF_FFFF),
        ),
        (
            OverlayMaterial::Image,
            B,
            linear,
            quad(0.3, 0.2, 0.95, 0.95, 0xC0FF_FFFF),
        ),
    ];
    batches
        .into_iter()
        .enumerate()
        .map(
            |(i, (material, texture, sampler, vertices))| OverlayItem::Triangles {
                material,
                texture,
                sampler,
                depth: OverlayDepth::Over,
                vertices,
                clip: clip(i),
            },
        )
        .collect()
}

/// `items` drawn on a fresh device: the frame's pixels (BGRA), and its digest where the device
/// keeps one.
fn draw(items: &[OverlayItem]) -> (Vec<u8>, Option<u64>, Backend) {
    let _gpu = gpu_lock();
    let mut gpu = test_gpu(W, H);
    gpu.set_frame_digest(true);
    let backend = gpu.backend();
    let mut r = SceneRenderer::on_device(gpu).expect("a renderer");
    r.overlay_upload(A, &checker()).expect("uploads");
    r.overlay_upload(B, &ramp()).expect("uploads");
    r.start_frame().expect("starts");
    r.draw_overlay(items).expect("draws");
    r.end_frame().expect("ends");
    let digest = r.world_mut_and_gpu().1.last_frame_digest();
    let (w, h, px) = r.capture_bgra().expect("reads back");
    assert_eq!((w, h), (W, H));
    (px, digest, backend)
}

#[test]
fn an_overlay_without_clips_records_what_it_always_did() {
    let (_, digest, backend) = draw(&list(&|_| None));
    match backend {
        Backend::Wgpu => assert_eq!(digest, Some(DIGEST_WGPU), "{digest:x?}"),
        Backend::Vulkan => assert_eq!(digest, Some(DIGEST_VULKAN), "{digest:x?}"),
        // The Direct3D 12 device keeps no digest; the pixels below hold it to the rest.
        _ => assert_eq!(digest, None),
    }
}

#[test]
fn a_clip_the_size_of_the_frame_changes_no_pixel() {
    let (plain, _, _) = draw(&list(&|_| None));
    let whole = Viewport {
        x: 0,
        y: 0,
        width: W,
        height: H,
    };
    let (clipped, _, _) = draw(&list(&|_| Some(whole)));
    assert!(plain.iter().any(|&b| b != 0), "something was drawn");
    assert_eq!(plain, clipped);
}

#[test]
fn a_clipped_batch_leaves_every_pixel_outside_its_clip_as_it_was() {
    // The text batch (index 1) cut to a rectangle that halves it.
    let cut = Viewport {
        x: 60,
        y: 40,
        width: 30,
        height: 50,
    };
    let (without, _, _) = draw(&list(&|_| None));
    let mut no_text = list(&|_| None);
    no_text.remove(1);
    let (bare, _, _) = draw(&no_text);
    let (clipped, _, _) = draw(&list(&|i| (i == 1).then_some(cut)));
    let at = |x: u32, y: u32| ((y * W + x) * 4) as usize;
    let mut inside_changed = 0;
    for y in 0..H {
        for x in 0..W {
            let i = at(x, y);
            let inside =
                (cut.x..cut.x + cut.width).contains(&x) && (cut.y..cut.y + cut.height).contains(&y);
            if inside {
                // Inside, the frame is the whole list's.
                assert_eq!(clipped[i..i + 4], without[i..i + 4], "({x}, {y}) inside");
                inside_changed += usize::from(clipped[i..i + 4] != bare[i..i + 4]);
            } else {
                // Outside, it is the list without the text batch.
                assert_eq!(clipped[i..i + 4], bare[i..i + 4], "({x}, {y}) outside");
            }
        }
    }
    assert!(inside_changed > 0, "the text batch drew inside its clip");
}

/// A plugin's window of its own drawing: a quad larger than the window, over an opaque texture,
/// lowered and drawn, colours every pixel inside the window's rectangle and none outside it.
#[test]
fn a_plugins_own_window_draws_its_texture_inside_its_rectangle_only() {
    use dereth_plugin_immediate::frame::{Command, DrawList, Frame, Rect, Vertex, Window};
    use dereth_plugin_immediate::lower::{self, Screen};

    let v = |x: f32, y: f32| Vertex {
        x,
        y,
        u: 0.5,
        v: 0.5,
        rgba: [255, 255, 255, 255],
    };
    let rect = Rect {
        x: 40.0,
        y: 30.0,
        w: 50.0,
        h: 40.0,
    };
    let frame = Frame {
        windows: vec![Window {
            id: 1,
            rect,
            captures: Default::default(),
            cursor: Default::default(),
            text_rect: None,
            lists: vec![DrawList {
                vertices: vec![v(0.0, 0.0), v(160.0, 0.0), v(160.0, 120.0), v(0.0, 120.0)],
                indices: vec![0, 1, 2, 0, 2, 3],
                commands: vec![Command {
                    clip: [0.0, 0.0, 160.0, 120.0],
                    texture: 7,
                    first: 0,
                    count: 6,
                    base: 0,
                }],
            }],
        }],
    };
    let screen = Screen {
        width: W,
        height: H,
        scale: 1.0,
    };
    // Texture 7 is the checker, opaque, sampled at its middle.
    let items = lower::frame(&frame, screen, &|id| (id == 7).then_some(A));
    assert_eq!(items.len(), 1);
    let (px, _, _) = draw(&items);
    let at = |x: u32, y: u32| ((y * W + x) * 4) as usize;
    for y in 0..H {
        for x in 0..W {
            let i = at(x, y);
            let inside = (40..90).contains(&x) && (30..70).contains(&y);
            assert_eq!(px[i..i + 3] != [0, 0, 0], inside, "({x}, {y})");
        }
    }
}
