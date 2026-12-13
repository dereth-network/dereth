//! A frame as the overlay batches a presentation draws: each command's triangles, de-indexed,
//! moved to clip space at the screen's scale, over the texture the caller names for its id, inside
//! its clip cut to its window and to the screen. Drawn as pictures are, the texture times the
//! vertex's colour and blended over the frame with straight alpha, sampled linearly.

use dereth_primitives::Viewport;
use dereth_ui_overlay::{
    OverlayDepth, OverlayItem, OverlayMaterial, OverlaySampler, OverlayTexture, OverlayVertex,
};

use crate::frame::{Frame, Window};

/// Where the windows are drawn: the screen's size in its own pixels, and how many of them one of
/// the plugin's logical pixels is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl Screen {
    /// The area in the plugin's logical pixels, as `ui.immediate.screen` tells it.
    #[must_use]
    pub fn logical(&self) -> (f32, f32) {
        #[allow(clippy::cast_precision_loss)] // screen sizes
        (
            self.width as f32 / self.scale,
            self.height as f32 / self.scale,
        )
    }
}

const LINEAR: OverlaySampler = OverlaySampler {
    point: false,
    wrap_u: false,
    wrap_v: false,
};

/// A clip in logical pixels (left, top, right, bottom), cut to the window and to the screen, as
/// screen pixels: the pixels whose centres it covers, rounded outward to whole pixels. `None`
/// when nothing is left of it.
fn clip_pixels(clip: [f32; 4], window: &Window, screen: Screen) -> Option<Viewport> {
    let r = window.rect;
    let x0 = clip[0].max(r.x) * screen.scale;
    let y0 = clip[1].max(r.y) * screen.scale;
    let x1 = clip[2].min(r.x + r.w) * screen.scale;
    let y1 = clip[3].min(r.y + r.h) * screen.scale;
    #[allow(clippy::cast_precision_loss)] // screen sizes
    let (sw, sh) = (screen.width as f32, screen.height as f32);
    let (x0, y0) = (x0.floor().clamp(0.0, sw), y0.floor().clamp(0.0, sh));
    let (x1, y1) = (x1.ceil().clamp(0.0, sw), y1.ceil().clamp(0.0, sh));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // LINT-OK: whole, and within the screen by the clamps above.
    Some(Viewport {
        x: x0 as u32,
        y: y0 as u32,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    })
}

/// Every triangle turned to wind counter-clockwise in clip space, as the overlay draws only those
/// that face it: a plugin's triangles are drawn whichever way they wind.
fn face_front(vertices: &mut [OverlayVertex]) {
    for t in vertices.as_chunks_mut::<3>().0 {
        let [a, b, c] = [t[0].position, t[1].position, t[2].position];
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if area < 0.0 {
            t.swap(1, 2);
        }
    }
}

/// The colour as the overlay packs it: `0xAARRGGBB`.
fn packed([r, g, b, a]: [u8; 4]) -> u32 {
    u32::from_be_bytes([a, r, g, b])
}

/// `window`'s commands as overlay batches, in order. A command whose texture `texture` does not
/// name, or whose clip leaves nothing, draws nothing.
#[must_use]
pub fn window(
    window: &Window,
    screen: Screen,
    texture: &dyn Fn(u32) -> Option<OverlayTexture>,
) -> Vec<OverlayItem> {
    #[allow(clippy::cast_precision_loss)] // screen sizes
    let (sw, sh) = (screen.width as f32, screen.height as f32);
    let mut out = Vec::new();
    for list in &window.lists {
        for cmd in &list.commands {
            let Some(tex) = texture(cmd.texture) else {
                continue;
            };
            let Some(clip) = clip_pixels(cmd.clip, window, screen) else {
                continue;
            };
            let first = cmd.first as usize;
            let mut vertices: Vec<OverlayVertex> = list.indices[first..first + cmd.count as usize]
                .iter()
                .map(|&i| {
                    let v = list.vertices[(i + cmd.base) as usize];
                    OverlayVertex {
                        position: [
                            v.x * screen.scale / sw * 2.0 - 1.0,
                            1.0 - v.y * screen.scale / sh * 2.0,
                            0.0,
                        ],
                        color: packed(v.rgba),
                        uv: [v.u, v.v],
                    }
                })
                .collect();
            if vertices.is_empty() {
                continue;
            }
            face_front(&mut vertices);
            out.push(OverlayItem::Triangles {
                material: OverlayMaterial::Image,
                texture: tex,
                sampler: LINEAR,
                depth: OverlayDepth::Over,
                vertices,
                clip: Some(clip),
            });
        }
    }
    out
}

/// Every window of `frame` as overlay batches, the first drawn first.
#[must_use]
pub fn frame(
    frame: &Frame,
    screen: Screen,
    texture: &dyn Fn(u32) -> Option<OverlayTexture>,
) -> Vec<OverlayItem> {
    frame
        .windows
        .iter()
        .flat_map(|w| window(w, screen, texture))
        .collect()
}
