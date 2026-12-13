//! The client's view of the world as the plugins' marks are drawn into it: where a place in the
//! world falls on the screen, and how far off, by the camera the client drew its world with.
//!
//! - **The camera** is the device's own: its world-to-view and view-to-clip transforms as the
//!   client left them after drawing the world, read before its interface is drawn, and the part of
//!   the screen the world is drawn in (the game's viewport), which the client works out itself.
//! - **Places** are each in a landblock's own frame, as the client keeps them; the camera's frame
//!   is its own landblock's. A place is carried into the camera's frame by the blocks between
//!   them. The camera's block is not read: it is the one that puts the camera beside the
//!   character, which the camera always stands near.
//! - **The client's frame is up by `z`**, the device's by its second axis: a place goes to the
//!   device as `(x, z, y)`.
//! - **Depth.** A mark keeps its own depth out to [`MARK_FAR`] metres from the camera, and beyond
//!   that the depth of [`MARK_FAR`]: whatever stands nearer than that in front of it hides it, and a
//!   far one (a town kilometres off) still shows over the sky, which the client draws in front of
//!   the farthest of the world.

use dereth_client_sdk::primitives::Position;

/// Metres along a landblock's side.
const BLOCK: f32 = 192.0;

/// How far from the camera a mark keeps its own depth, metres; past it, the depth of this
/// distance. The client's perspective has its near plane at a tenth of a metre and its far at 4,000
/// metres, so a point `d` metres off is at a depth of about `1 - 0.1 / d`: 10 m is 0.99, 100 m
/// 0.999. The client writes its sky's depth: read in the live client, mostly between 0.999 and
/// 0.9999 (a hundred metres to a kilometre), once between 0.99 and 0.999. At 90 m (about 0.99889)
/// whatever stands within 90 m in front of a mark hides it, and a far mark shows over a sky
/// written at 0.999 or farther; a sky written nearer than that hides a far mark, and a far mark
/// behind land more than 90 m off shows through it.
pub const MARK_FAR: f32 = 90.0;

/// A place on the screen: its pixel, and its depth as the depth buffer holds it (0 at the near
/// plane, 1 at the far).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnScreen {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// The client's camera this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldView {
    /// The world-to-view transform, row by row, places as rows (`[x y z 1] * view`).
    pub view: [f32; 16],
    /// The view-to-clip transform, the same way.
    pub clip: [f32; 16],
    /// The part of the screen the world is drawn in: left, top, width, height, in pixels.
    pub viewport: (f32, f32, f32, f32),
    /// The landblock whose frame the camera's is, by its grid place.
    pub block: (i32, i32),
}

/// A landblock's grid place, from a cell id: east, then north.
fn grid(p: &Position) -> (i32, i32) {
    (
        i32::try_from(p.cell.0 >> 24).unwrap_or(0),
        i32::try_from((p.cell.0 >> 16) & 0xFF).unwrap_or(0),
    )
}

impl WorldView {
    /// The camera of the device's transforms `view` and `clip` and the game's `viewport`, its
    /// landblock the one that puts it beside the character at `near`. `None` when `view` is no
    /// camera (its turn not a rotation).
    #[must_use]
    pub fn new(
        view: [f32; 16],
        clip: [f32; 16],
        viewport: (f32, f32, f32, f32),
        near: &Position,
    ) -> Option<Self> {
        // The camera's place in its own block's frame: the view's turn undone from its move.
        let r = |i: usize, j: usize| view[i * 4 + j];
        let t = [view[12], view[13], view[14]];
        let det = r(0, 0) * (r(1, 1) * r(2, 2) - r(1, 2) * r(2, 1))
            - r(0, 1) * (r(1, 0) * r(2, 2) - r(1, 2) * r(2, 0))
            + r(0, 2) * (r(1, 0) * r(2, 1) - r(1, 1) * r(2, 0));
        if !(0.5..1.5).contains(&det.abs()) {
            return None;
        }
        let at: Vec<f32> = (0..3)
            .map(|i| -(0..3).map(|j| t[j] * r(i, j)).sum::<f32>())
            .collect();
        // Swizzled back to the client's frame: (x, z, y) to (x, y, z).
        let (cx, cy) = (at[0], at[2]);
        let (px, py) = (near.frame.origin.x, near.frame.origin.y);
        let (bx, by) = grid(near);
        let step = |d: f32| dereth_client_sdk::num::to_i32((d / BLOCK).round());
        Some(Self {
            view,
            clip,
            viewport,
            block: (bx + step(px - cx), by + step(py - cy)),
        })
    }

    /// Place `p` in the camera's own block's frame: metres east, north and up from its corner.
    #[must_use]
    pub fn in_frame(&self, p: &Position) -> [f32; 3] {
        let (bx, by) = grid(p);
        #[allow(clippy::cast_precision_loss)] // a few blocks apart
        let (dx, dy) = (
            (bx - self.block.0) as f32 * BLOCK,
            (by - self.block.1) as f32 * BLOCK,
        );
        let o = p.frame.origin;
        [o.x + dx, o.y + dy, o.z]
    }

    /// Place `p` in the camera's view: its coordinates along the view's axes, the third how far in
    /// front of the camera.
    #[must_use]
    pub fn in_view(&self, p: &Position) -> [f32; 3] {
        self.in_view_of(self.in_frame(p))
    }

    /// A point of the camera's block's frame (as [`Self::in_frame`] gives) in the camera's view.
    #[must_use]
    pub fn in_view_of(&self, f: [f32; 3]) -> [f32; 3] {
        let q = [f[0], f[2], f[1]];
        let v = &self.view;
        let mut out = [0.0f32; 3];
        for (c, slot) in out.iter_mut().enumerate() {
            *slot = q[0] * v[c] + q[1] * v[4 + c] + q[2] * v[8 + c] + v[12 + c];
        }
        out
    }

    /// The depth the depth buffer holds for a point `d` metres in front of the camera.
    #[must_use]
    pub fn depth_at(&self, d: f32) -> f32 {
        let c = &self.clip;
        let z = d * c[10] + c[14];
        let w = d * c[11] + c[15];
        if w.abs() < f32::EPSILON {
            return 1.0;
        }
        z / w
    }

    /// Where a point `v` of the view (as [`Self::in_view`] gives) falls on the screen, its depth
    /// held to [`MARK_FAR`]'s; `None` behind the near plane.
    #[must_use]
    pub fn on_screen_of(&self, v: [f32; 3]) -> Option<OnScreen> {
        let c = &self.clip;
        let clip = |k: usize| v[0] * c[k] + v[1] * c[4 + k] + v[2] * c[8 + k] + c[12 + k];
        let w = clip(3);
        if w <= NEAR {
            return None;
        }
        let (nx, ny, nz) = (clip(0) / w, clip(1) / w, clip(2) / w);
        let (left, top, width, height) = self.viewport;
        Some(OnScreen {
            x: left + (nx + 1.0) * 0.5 * width,
            y: top + (1.0 - ny) * 0.5 * height,
            z: nz.min(self.depth_at(MARK_FAR)),
        })
    }

    /// How many pixels a metre across spans at `d` metres in front of the camera.
    #[must_use]
    pub fn pixels_per_metre(&self, d: f32) -> f32 {
        if d <= NEAR {
            return 0.0;
        }
        self.clip[5] * self.viewport.3 * 0.5 / d
    }

    /// Where place `p` falls on the screen, as [`Self::on_screen_of`].
    #[must_use]
    pub fn on_screen(&self, p: &Position) -> Option<OnScreen> {
        self.on_screen_of(self.in_view(p))
    }

    /// The part of the line from `a` to `b` in front of the camera, on the screen: its two ends;
    /// `None` where all of it is behind.
    #[must_use]
    pub fn segment(&self, a: &Position, b: &Position) -> Option<(OnScreen, OnScreen)> {
        let (mut va, mut vb) = (self.in_view(a), self.in_view(b));
        let front = |v: &[f32; 3]| v[2] > NEAR;
        match (front(&va), front(&vb)) {
            (false, false) => return None,
            (true, true) => {}
            (a_in, _) => {
                // Cut where it crosses the near plane, a little in front of it.
                let (inside, outside) = if a_in { (va, vb) } else { (vb, va) };
                let f = (inside[2] - NEAR * 1.01) / (inside[2] - outside[2]);
                let cut = [
                    inside[0] + (outside[0] - inside[0]) * f,
                    inside[1] + (outside[1] - inside[1]) * f,
                    inside[2] + (outside[2] - inside[2]) * f,
                ];
                if a_in {
                    vb = cut;
                } else {
                    va = cut;
                }
            }
        }
        Some((self.on_screen_of(va)?, self.on_screen_of(vb)?))
    }
}

/// The nearest a point may be in front of the camera and be drawn, metres: the client's near
/// plane.
pub const NEAR: f32 = 0.1;

#[cfg(test)]
pub(crate) mod tests {
    //! Behaviour: none (the retail host's own reading of the client's camera)
    use super::*;
    use dereth_client_sdk::primitives::{CellId, Frame, Quat, Vec3};

    /// A camera at `at` (in block `cell`'s frame, `z` up) looking north, level: its view, as the
    /// client makes it (the axes' rows, `y` and `z` swapped for the device), and a perspective of
    /// 60° with the client's near and far planes, on an 800 by 600 viewport.
    pub(crate) fn camera(at: Vec3) -> ([f32; 16], [f32; 16]) {
        // The camera's axes in the client's frame: right is east, forward north, up up.
        let (x, y, z) = ([1.0f32, 0.0, 0.0], [0.0f32, 1.0, 0.0], [0.0f32, 0.0, 1.0]);
        // Swizzled: a place goes as (x, z, y); view axes (right, up, forward).
        let sw = |v: [f32; 3]| [v[0], v[2], v[1]];
        let (xs, ys, zs) = (sw(x), sw(z), sw(y));
        let p = sw([at.x, at.y, at.z]);
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let view = [
            xs[0],
            ys[0],
            zs[0],
            0.0,
            xs[1],
            ys[1],
            zs[1],
            0.0,
            xs[2],
            ys[2],
            zs[2],
            0.0,
            -dot(p, xs),
            -dot(p, ys),
            -dot(p, zs),
            1.0,
        ];
        let (zn, zf) = (0.1f32, 4000.0f32);
        // 1 / tan(30°): a field of view of 60°.
        let h = 1.732_050_8_f32;
        let w = h / (800.0 / 600.0);
        let q = zf / (zf - zn);
        let clip = [
            w,
            0.0,
            0.0,
            0.0,
            0.0,
            h,
            0.0,
            0.0,
            0.0,
            0.0,
            q,
            1.0,
            0.0,
            0.0,
            -q * zn,
            0.0,
        ];
        (view, clip)
    }

    fn at(cell: u32, x: f32, y: f32, z: f32) -> Position {
        Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
    }

    const VIEWPORT: (f32, f32, f32, f32) = (0.0, 0.0, 800.0, 600.0);

    /// A place straight ahead falls in the middle of the viewport, one to the east right of it,
    /// one above higher on the screen, and one behind the camera nowhere.
    #[test]
    fn a_place_falls_on_the_screen_where_the_camera_sees_it() {
        let (view, clip) = camera(Vec3::new(100.0, 100.0, 10.0));
        let me = at(0xA9B4_0001, 100.0, 105.0, 10.0);
        let v = WorldView::new(view, clip, VIEWPORT, &me).expect("a camera");
        assert_eq!(v.block, (0xA9, 0xB4));
        let ahead = v
            .on_screen(&at(0xA9B4_0001, 100.0, 120.0, 10.0))
            .expect("in front");
        assert!(
            (ahead.x - 400.0).abs() < 0.5 && (ahead.y - 300.0).abs() < 0.5,
            "{ahead:?}"
        );
        let right = v
            .on_screen(&at(0xA9B4_0001, 105.0, 120.0, 10.0))
            .expect("in front");
        assert!(right.x > 450.0, "{right:?}");
        let up = v
            .on_screen(&at(0xA9B4_0001, 100.0, 120.0, 15.0))
            .expect("in front");
        assert!(up.y < 250.0, "{up:?}");
        assert!(v.on_screen(&at(0xA9B4_0001, 100.0, 80.0, 10.0)).is_none());
    }

    /// A place in the next block north is carried across the block's edge: the same spot whether
    /// named from its own block or the camera's; and the camera's block is the one beside the
    /// character, though the character stands across an edge from it.
    #[test]
    fn a_place_in_another_block_is_carried_into_the_cameras() {
        let (view, clip) = camera(Vec3::new(100.0, 185.0, 10.0));
        // The character just over the edge, in the block to the north.
        let me = at(0xA9B5_0001, 100.0, 3.0, 10.0);
        let v = WorldView::new(view, clip, VIEWPORT, &me).expect("a camera");
        assert_eq!(v.block, (0xA9, 0xB4));
        let there = v
            .on_screen(&at(0xA9B5_0001, 100.0, 20.0, 10.0))
            .expect("in front");
        let here = v
            .on_screen(&at(0xA9B4_0001, 100.0, 212.0, 10.0))
            .expect("in front");
        assert!((there.x - here.x).abs() < 0.01 && (there.z - here.z).abs() < 1e-6);
    }

    /// A mark keeps its own depth near by, and past [`MARK_FAR`] takes the depth of that distance:
    /// a town kilometres off is no deeper than a mark at [`MARK_FAR`], and in front of a sky drawn
    /// at that depth or farther.
    #[test]
    fn a_far_mark_is_held_to_the_depth_of_its_bound() {
        let (view, clip) = camera(Vec3::new(100.0, 100.0, 10.0));
        let v = WorldView::new(view, clip, VIEWPORT, &at(0xA9B4_0001, 100.0, 100.0, 10.0))
            .expect("a camera");
        let near = v
            .on_screen(&at(0xA9B4_0001, 100.0, 130.0, 10.0))
            .expect("in front");
        assert!((near.z - v.depth_at(30.0)).abs() < 1e-6);
        let bound = v.depth_at(MARK_FAR);
        let far = v
            .on_screen(&at(0xA9C4_0001, 100.0, 100.0, 10.0))
            .expect("in front");
        assert_eq!(far.z, bound, "held to the bound");
        // About 1 - 0.1 / 90: in front of a sky at 0.999.
        assert!(bound < 0.999 && bound > 0.998, "{bound}");
    }

    /// A line partly behind the camera is cut where it crosses the near plane: what is in front is
    /// drawn; a line all behind is not.
    #[test]
    fn a_line_partly_behind_the_camera_is_cut_at_the_near_plane() {
        let (view, clip) = camera(Vec3::new(100.0, 100.0, 10.0));
        let v = WorldView::new(view, clip, VIEWPORT, &at(0xA9B4_0001, 100.0, 100.0, 10.0))
            .expect("a camera");
        let (a, b) = v
            .segment(
                &at(0xA9B4_0001, 100.0, 90.0, 9.0),
                &at(0xA9B4_0001, 100.0, 130.0, 9.0),
            )
            .expect("part in front");
        assert!(a.z >= 0.0 && b.z > a.z, "{a:?} {b:?}");
        assert!(v
            .segment(
                &at(0xA9B4_0001, 100.0, 90.0, 9.0),
                &at(0xA9B4_0001, 100.0, 80.0, 9.0)
            )
            .is_none());
    }

    /// A transform that is no camera's (not a rotation) is no view.
    #[test]
    fn a_transform_that_is_no_camera_is_no_view() {
        let (_, clip) = camera(Vec3::new(0.0, 0.0, 0.0));
        let flat = [0.0f32; 16];
        assert!(WorldView::new(flat, clip, VIEWPORT, &at(0xA9B4_0001, 1.0, 1.0, 1.0)).is_none());
    }
}
