//! The plugins' marks and shapes in the world, as the retail client draws them under its
//! interface: each resolved by the plugin host where it stands this frame
//! ([`dereth_client_sdk::plugins::overlay::Overlays`]), and put on the screen by the client's own
//! camera ([`crate::world_view`]).
//!
//! - **A marker** (`overlay.world`) is a dot where its place falls, its label over it.
//! - **A line, a ring or a square** is its outline in the world, each stretch a band of its width
//!   in pixels between its two ends' places on the screen, each end at its own depth.
//! - **Floating text** and **a nametag** are their label where they stand.
//! - **Depth.** Each is tested against the depth the world was drawn with, hidden where the world
//!   stands in front of it, unless it says `on_top`; its depth is held as [`crate::world_view`]
//!   holds a mark's. A label is tested at its place's depth.
//! - **Not here:** a path and a batch (the plugins' own pictures of the world), drawn apart.

use dereth_client_sdk::plugins::overlay::{Kind, OverlayView, Overlays, ShapeKind};

use crate::draw::{MarkLook, Vertex};
use crate::world_view::{OnScreen, WorldView};

/// A marker's dot, pixels a side.
pub const DOT: f32 = 7.0;
/// How far above a marker's dot its label stands, pixels.
pub const LABEL_UP: f32 = 18.0;

/// A label standing at a place in the world: its pixel (centred on `x`, its top at `y`), its depth,
/// what it says, its colour (`0xAARRGGBB`), and whether it is drawn over the world.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub text: String,
    pub color: u32,
    pub on_top: bool,
}

/// What the plugins' marks and shapes put on the screen this frame: the triangles tested against
/// the world's depth, those drawn over it, and the labels; and, for a test's look at them, each
/// marker's dot, where it falls (none behind the camera) and at what depth.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorldMarks {
    pub tested: Vec<Vertex>,
    pub on_top: Vec<Vertex>,
    pub labels: Vec<Label>,
    pub dots: Vec<MarkLook>,
}

impl WorldMarks {
    /// Whether there is nothing to draw.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tested.is_empty() && self.on_top.is_empty() && self.labels.is_empty()
    }
}

/// A screen point as a vertex of `color` (`0xRRGGBB`, made opaque).
fn vertex(x: f32, y: f32, z: f32, color: u32) -> Vertex {
    Vertex {
        x,
        y,
        z,
        rhw: 1.0,
        color: color | 0xFF00_0000,
        u: 0.0,
        v: 0.0,
    }
}

/// A square of `side` pixels about `at`, at its depth.
fn dot(at: OnScreen, side: f32, color: u32) -> [Vertex; 6] {
    let h = side / 2.0;
    let c = |x: f32, y: f32| vertex(at.x + x, at.y + y, at.z, color);
    let (a, b, d, e) = (c(-h, -h), c(h, -h), c(h, h), c(-h, h));
    [a, b, d, a, d, e]
}

/// The band of `width` pixels from `a` to `b`, each end at its own depth.
fn band(a: OnScreen, b: OnScreen, width: f32, color: u32) -> Option<[Vertex; 6]> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.01 {
        return None;
    }
    let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
    let p = |s: OnScreen, k: f32| vertex(s.x + nx * k, s.y + ny * k, s.z, color);
    let (a0, a1, b0, b1) = (p(a, 1.0), p(a, -1.0), p(b, 1.0), p(b, -1.0));
    Some([a0, b0, b1, a0, b1, a1])
}

/// Every plugin's marks and shapes this frame, on the screen by `view`.
#[must_use]
pub fn world_marks(overlays: &Overlays, view: &WorldView) -> WorldMarks {
    let mut out = WorldMarks::default();
    for m in &overlays.markers {
        marks_of(m, view, &mut out);
    }
    out
}

/// One mark's or shape's part.
fn marks_of(m: &OverlayView, view: &WorldView, out: &mut WorldMarks) {
    let label = |at: OnScreen, up: f32, out: &mut WorldMarks| {
        if !m.label.is_empty() {
            out.labels.push(Label {
                x: at.x,
                y: at.y - up,
                z: at.z,
                text: m.label.clone(),
                color: m.color | 0xFF00_0000,
                on_top: m.on_top,
            });
        }
    };
    let mut triangles: Vec<Vertex> = Vec::new();
    match (m.kind, m.shape) {
        (Kind::World, _) => {
            let seen = m.at.as_ref().and_then(|p| view.on_screen(p));
            out.dots.push(MarkLook {
                label: m.label.clone(),
                at: seen.map(|s| (s.x, s.y)),
                depth: seen.map_or(0.0, |s| s.z),
            });
            if let Some(at) = seen {
                triangles.extend(dot(at, DOT, m.color));
                label(at, LABEL_UP, out);
            }
        }
        (Kind::Shape, Some(ShapeKind::Line | ShapeKind::Ring | ShapeKind::Square)) => {
            #[allow(clippy::cast_precision_loss)] // 1 to 6 pixels
            let width = m.width.clamp(1, 6) as f32;
            for pair in m.path.windows(2) {
                if let Some(b) = view
                    .segment(&pair[0], &pair[1])
                    .and_then(|(a, b)| band(a, b, width, m.color))
                {
                    triangles.extend(b);
                }
            }
            if let Some(at) = m.at.as_ref().and_then(|p| view.on_screen(p)) {
                label(at, LABEL_UP, out);
            }
        }
        (Kind::Shape, Some(ShapeKind::Text)) | (Kind::Nametag, _) => {
            if let Some(at) = m.at.as_ref().and_then(|p| view.on_screen(p)) {
                label(at, 0.0, out);
            }
        }
        _ => {}
    }
    if m.on_top {
        out.on_top.extend(triangles);
    } else {
        out.tested.extend(triangles);
    }
}
