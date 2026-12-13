//! The plugins' pictures drawn through the world, as the retail client draws them under its
//! interface: a journey's way (the wisp and its motes) and its end (the selection's ring and the
//! arrow over it), the plugins' paths in their looks, and each plugin's batch of lines, rings and
//! filled triangles. Each is put on the screen by the client's own camera ([`crate::world_view`])
//! and tested against the depth the world was drawn with, unless it says `on_top`.
//!
//! - **Bands** (the wisp, a mote, the arrow, a path) are the interface kit's
//!   ([`dereth_ui_kit::trail`]): a line of places, each held a `lift` over the ground, turned
//!   to face the camera. Here a band is turned on the screen: each place's two edges stand across
//!   the band's line there, its half width apart at that place's distance.
//! - **The ground** under a place is the land's own height outdoors where the host has the land
//!   at hand; a place higher than that (or indoors, or without the land) is held over its own
//!   height.
//! - **A ring on the ground** (the journey's end) is its picture laid flat, turned about its
//!   middle.
//! - **A batch** is its filled triangles, each corner where it stands.
//! - **What is cut:** a stretch of a band, a ring or a triangle with a corner behind the camera's
//!   near plane is left out; a depth past [`crate::world_view::MARK_FAR`]'s is held to it.

use dereth_client_sdk::plugins::batch::Batch;
use dereth_client_sdk::plugins::overlay::{Kind, OverlayView, Overlays, ShapeKind};
use dereth_client_sdk::primitives::Position;
use dereth_ui_kit::trail;
use dereth_ui_overlay::{GroundMark, OverlayTexture, PathLook, WorldBand};

use crate::draw::Vertex;
use crate::world_view::{WorldView, NEAR};

/// One thing to draw: its triangles (three corners each, on the screen), the picture they are
/// drawn with (none for plain colour), whether they are tested against the world's depth, and,
/// for a test's look, what it is and a few of its places on the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct BandDraw {
    pub what: String,
    pub texture: Option<OverlayTexture>,
    pub vertices: Vec<Vertex>,
    pub depth: bool,
    /// A few of its places on the screen, each with its depth.
    pub samples: Vec<(f32, f32, f32)>,
}

/// The most places of a band or triangles of a batch a test looks at.
pub const SAMPLES: usize = 5;

/// What the picture of a path of the plugin's own is: its texture and its width over its height;
/// none where the host has no such picture (yet).
pub type PictureOf<'a> = dyn Fn(&str, &str) -> Option<(OverlayTexture, f32)> + 'a;

/// Every journey's way and end, path and batch this frame, on the screen by `view`, at the
/// overlays' time; the ground under a place by `ground`, a plugin's picture by `picture`.
#[must_use]
pub fn world_bands(
    overlays: &Overlays,
    batches: &[(String, std::sync::Arc<Batch>)],
    view: &WorldView,
    ground: &dyn Fn(&Position) -> Option<f32>,
    picture: &PictureOf<'_>,
) -> Vec<BandDraw> {
    let time = overlays.time;
    let (step, between) = (
        dereth_client_sdk::plugins::trail::TRAIL_STEP,
        dereth_client_sdk::plugins::trail::between,
    );
    let body = trail::BODY_HEIGHT;
    let mut out = Vec::new();
    let band = |what: String, b: &WorldBand<Position>, depth: bool| {
        let (vertices, samples) = band_triangles(b, view, ground);
        (!vertices.is_empty()).then_some(BandDraw {
            what,
            texture: Some(b.texture),
            vertices,
            depth,
            samples,
        })
    };
    for m in &overlays.markers {
        let strength = |m: &OverlayView| match m.color >> 24 {
            0 => 1.0,
            #[allow(clippy::cast_precision_loss)] // 1 to 255
            a => a as f32 / 255.0,
        };
        match (m.kind, m.shape) {
            (Kind::Shape, Some(ShapeKind::Trail)) => {
                let s = (strength(m), m.along);
                out.extend(band(
                    "journey's way".to_owned(),
                    &trail::wisp(&m.path, step, body, time, 1.0, s, between),
                    true,
                ));
                for mote in trail::motes(&m.path, step, body, time, s.0, between) {
                    out.extend(band("journey's mote".to_owned(), &mote, true));
                }
            }
            (Kind::Shape, Some(ShapeKind::Goal)) => {
                if let Some(at) = m.at {
                    let ring = trail::goal_ring(at, time);
                    let (vertices, samples) = ground_triangles(&ring, view, ground);
                    if !vertices.is_empty() {
                        out.push(BandDraw {
                            what: "journey's end".to_owned(),
                            texture: Some(ring.texture),
                            vertices,
                            depth: true,
                            samples,
                        });
                    }
                    out.extend(band(
                        "journey's end's arrow".to_owned(),
                        &trail::goal_arrow(at, time),
                        true,
                    ));
                }
            }
            (Kind::Shape, Some(ShapeKind::Path)) => {
                let Some(style) = &m.style else { continue };
                let (texture, aspect) = match &style.look {
                    PathLook::Image(name) => match picture(&m.plugin, name) {
                        Some(p) => p,
                        None => continue,
                    },
                    look => (
                        trail::look_texture(look).unwrap_or(trail::WISP_TEXTURE),
                        1.0,
                    ),
                };
                let what = if m.label.is_empty() {
                    format!("path {} of {}", m.id, m.plugin)
                } else {
                    format!("path {}", m.label)
                };
                out.extend(band(
                    what,
                    &trail::path_band(
                        &m.path,
                        step,
                        style,
                        body,
                        time,
                        texture,
                        aspect,
                        (strength(m), m.along),
                        between,
                    ),
                    !m.on_top,
                ));
            }
            _ => {}
        }
    }
    for (plugin, b) in batches {
        let place = |p: &Position| Some(view.in_frame(&held(p, ground, 0.0)));
        let corners = b.triangles(&place);
        let mut vertices = Vec::with_capacity(corners.len());
        let mut samples = Vec::new();
        let every = (corners.len() / 3 / SAMPLES).max(1);
        for (k, t) in corners.as_chunks::<3>().0.iter().enumerate() {
            let seen: Vec<_> = t
                .iter()
                .filter_map(|&(f, c)| {
                    let v = view.in_view_of(f);
                    (v[2] > NEAR)
                        .then(|| view.on_screen_of(v))
                        .flatten()
                        .map(|s| vertex(s.x, s.y, s.z, 1.0 / v[2], c, 0.0, 0.0))
                })
                .collect();
            if seen.len() == 3 {
                if k % every == 0 && samples.len() < SAMPLES {
                    samples.push((
                        (seen[0].x + seen[1].x + seen[2].x) / 3.0,
                        (seen[0].y + seen[1].y + seen[2].y) / 3.0,
                        (seen[0].z + seen[1].z + seen[2].z) / 3.0,
                    ));
                }
                vertices.extend(seen);
            }
        }
        if !vertices.is_empty() {
            out.push(BandDraw {
                what: format!("batch of {plugin}"),
                texture: None,
                vertices,
                depth: !b.on_top,
                samples,
            });
        }
    }
    out
}

/// `p` held over the ground under it by `lift` metres: at the land's height there, or its own
/// where that is higher or the land is not at hand.
fn held(p: &Position, ground: &dyn Fn(&Position) -> Option<f32>, lift: f32) -> Position {
    let mut q = *p;
    let base = ground(p).map_or(p.frame.origin.z, |g| g.max(p.frame.origin.z));
    q.frame.origin.z = base + lift;
    q
}

#[allow(clippy::too_many_arguments)]
fn vertex(x: f32, y: f32, z: f32, rhw: f32, color: u32, u: f32, v: f32) -> Vertex {
    Vertex {
        x,
        y,
        z,
        rhw,
        color,
        u,
        v,
    }
}

/// A band's place on the screen: across, down, its depth, how far in front of the camera, and its
/// half width there in pixels.
type Placed = (f32, f32, f32, f32, f32);

/// A band's triangles on the screen, and a few of its places there.
fn band_triangles(
    b: &WorldBand<Position>,
    view: &WorldView,
    ground: &dyn Fn(&Position) -> Option<f32>,
) -> (Vec<Vertex>, Vec<(f32, f32, f32)>) {
    // Each place on the screen, how far in front, and its band's half width there in pixels.
    let placed: Vec<Option<Placed>> = b
        .points
        .iter()
        .map(|p| {
            let v = view.in_view(&held(&p.at, ground, p.lift));
            if v[2] <= NEAR {
                return None;
            }
            let s = view.on_screen_of(v)?;
            Some((
                s.x,
                s.y,
                s.z,
                v[2],
                p.half_width * view.pixels_per_metre(v[2]),
            ))
        })
        .collect();
    let mut vertices = Vec::new();
    let mut samples = Vec::new();
    let every = (placed.len() / SAMPLES).max(1);
    let edges = |i: usize| -> Option<[Vertex; 2]> {
        let (x, y, z, d, half) = placed[i]?;
        let p = &b.points[i];
        // The band's line on the screen there, from the place before to the place after.
        let before = i
            .checked_sub(1)
            .and_then(|k| placed[k])
            .unwrap_or((x, y, z, d, half));
        let after = placed
            .get(i + 1)
            .copied()
            .flatten()
            .unwrap_or((x, y, z, d, half));
        let (dx, dy) = (after.0 - before.0, after.1 - before.1);
        let len = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = if len < 1e-3 {
            (1.0, 0.0)
        } else {
            (-dy / len, dx / len)
        };
        let rhw = 1.0 / d;
        Some([
            vertex(x + nx * half, y + ny * half, z, rhw, p.tint, p.u, 0.0),
            vertex(x - nx * half, y - ny * half, z, rhw, p.tint, p.u, 1.0),
        ])
    };
    for i in 0..placed.len() {
        if let Some((x, y, z, ..)) = placed[i] {
            // Inside it, where it has its width: its ends start and end thin.
            if i % every == every / 2 && i > 0 && i + 1 < placed.len() && samples.len() < SAMPLES {
                samples.push((x, y, z));
            }
        }
        if i + 1 == placed.len() {
            break;
        }
        if let (Some([a0, a1]), Some([b0, b1])) = (edges(i), edges(i + 1)) {
            vertices.extend([a0, b0, b1, a0, b1, a1]);
        }
    }
    // A band of two places (a mote, the arrow) is looked at between them.
    if samples.is_empty() && placed.len() == 2 {
        if let (Some(a), Some(b)) = (placed[0], placed[1]) {
            samples.push(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0));
        }
    }
    (vertices, samples)
}

/// A picture laid flat on the ground, on the screen: two triangles, and its middle.
fn ground_triangles(
    g: &GroundMark<Position>,
    view: &WorldView,
    ground: &dyn Fn(&Position) -> Option<f32>,
) -> (Vec<Vertex>, Vec<(f32, f32, f32)>) {
    let at = held(&g.at, ground, 0.03);
    let middle = view.in_frame(&at);
    let (s, c) = (
        dereth_client_sdk::num::math::sinf(g.turn),
        dereth_client_sdk::num::math::cosf(g.turn),
    );
    let [u0, v0, u1, v1] = g.uv;
    let corner = |dx: f32, dy: f32, u: f32, v: f32| {
        let (x, y) = (dx * c - dy * s, dx * s + dy * c);
        let f = [
            middle[0] + x * g.radius,
            middle[1] + y * g.radius,
            middle[2],
        ];
        let w = view.in_view_of(f);
        (w[2] > NEAR)
            .then(|| view.on_screen_of(w))
            .flatten()
            .map(|p| vertex(p.x, p.y, p.z, 1.0 / w[2], g.tint, u, v))
    };
    let corners = [
        corner(-1.0, 1.0, u0, v0),
        corner(1.0, 1.0, u1, v0),
        corner(1.0, -1.0, u1, v1),
        corner(-1.0, -1.0, u0, v1),
    ];
    let [Some(a), Some(b), Some(cc), Some(d)] = corners else {
        return (Vec::new(), Vec::new());
    };
    let samples = view
        .on_screen(&at)
        .map(|p| vec![(p.x, p.y, p.z)])
        .unwrap_or_default();
    (vec![a, b, cc, a, cc, d], samples)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the retail host's own drawing of a journey through the world)
    use super::*;
    use dereth_client_sdk::primitives::{CellId, Frame, Quat, Vec3};

    fn place(x: f32, y: f32, z: f32) -> Position {
        Position::new(
            CellId(0xA9B4_0019),
            Frame::new(Vec3::new(x, y, z), Quat::IDENTITY),
        )
    }

    fn shape(kind: ShapeKind, at: Option<Position>, path: Vec<Position>) -> OverlayView {
        OverlayView {
            plugin: "test.journey".to_owned(),
            id: -3,
            kind: Kind::Shape,
            label: String::new(),
            color: 0,
            icon: None,
            object: None,
            at,
            points: Vec::new(),
            line: false,
            shape: Some(kind),
            path,
            width: 2,
            on_top: false,
            reach: None,
            style: None,
            along: 0.0,
        }
    }

    #[test]
    fn a_shown_journeys_way_and_end_are_drawn_in_the_interfaces_own_pictures() {
        let (v, c) = crate::world_view::tests::camera(Vec3::new(70.0, 30.0, 96.0));
        let view = WorldView::new(v, c, (0.0, 0.0, 800.0, 600.0), &place(70.0, 30.0, 94.0))
            .expect("a camera");
        let way: Vec<Position> = (0..50)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let y = 31.0 + i as f32 * dereth_client_sdk::plugins::trail::TRAIL_STEP;
                place(70.0, y, 94.0)
            })
            .collect();
        let overlays = Overlays {
            player: Some(place(70.0, 30.0, 94.0)),
            markers: vec![
                shape(ShapeKind::Trail, None, way),
                shape(ShapeKind::Goal, Some(place(70.0, 45.0, 94.0)), Vec::new()),
            ],
            time: 1.5,
        };
        let drawn = world_bands(&overlays, &[], &view, &|_| None, &|_, _| None);
        let what: Vec<(&str, Option<OverlayTexture>)> =
            drawn.iter().map(|d| (d.what.as_str(), d.texture)).collect();
        assert_eq!(what[0], ("journey's way", Some(trail::WISP_TEXTURE)));
        assert!(what.contains(&("journey's mote", Some(trail::MOTE_TEXTURE))));
        assert!(what.contains(&("journey's end", Some(trail::GOAL_TEXTURE))));
        assert!(what.contains(&("journey's end's arrow", Some(trail::ARROW_TEXTURE))));
        assert!(drawn.iter().all(|d| d.depth && !d.vertices.is_empty()));
        // Each is looked at somewhere: a band of two places (the arrow, a mote) between them.
        assert!(drawn.iter().all(|d| !d.samples.is_empty()), "{what:?}");
        // The way held over the ground at the middle of the body: each place looked at (the 5th,
        // 15th, ... of its 50) above where it goes through on the ground.
        let way = &drawn[0];
        assert_eq!(way.samples.len(), 5);
        for (k, s) in way.samples.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 31.0 + (5 + k * 10) as f32 * dereth_client_sdk::plugins::trail::TRAIL_STEP;
            let on_ground = view.on_screen(&place(70.0, y, 94.0)).expect("in front");
            assert!(s.1 < on_ground.y - 1.0, "{k}: {s:?} {on_ground:?}");
        }
    }
}
