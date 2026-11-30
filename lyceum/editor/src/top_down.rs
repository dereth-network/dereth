//! The view from straight above: the world drawn orthographically, north up, a set height of it
//! from the view's top to its bottom. The right button's drag slides the world under the
//! pointer, the wheel shows less of it or more, and the movement keys slide the view along the
//! ground. A pick is a pixel's ray as from any view ([`crate::view`]), falling straight down.
//! Leaving gives back the camera it was entered from.
//!
//! The camera stands over the ground under it, at least [`ABOVE`] meters and as high as the view
//! is tall, so what stands or rises in view stays below it.

use crate::camera::{FlyCamera, Held};
use crate::view::View;

/// The pitch that looks straight down.
pub const STRAIGHT_DOWN: f32 = -std::f32::consts::FRAC_PI_2;

/// How many meters of the world the view shows from its top to its bottom when first entered: a
/// little more than a landblock.
pub const HEIGHT: f32 = 250.0;

/// The fewest and most meters of the world the view shows from its top to its bottom.
pub const HEIGHTS: std::ops::RangeInclusive<f32> = 10.0..=3000.0;

/// How much less of the world a notch of the wheel away from the player shows.
pub const ZOOM: f32 = 1.25;

/// The least the camera stands over the ground under it, in meters.
pub const ABOVE: f32 = 100.0;

/// How far the movement keys slide the view a second, as a share of its height.
pub const SLIDE: f32 = 0.5;

/// The view from above, while it is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopDown {
    /// The camera it was entered from, which leaving gives back.
    pub back: FlyCamera,
    /// The meters of the world from the view's top to its bottom.
    pub height: f32,
}

impl TopDown {
    /// Look straight down from over `camera`, north up, standing over `ground` (the ground's
    /// height under it). Answers the view and its camera.
    #[must_use]
    pub fn enter(camera: FlyCamera, ground: f32) -> (Self, FlyCamera) {
        let view = Self {
            back: camera,
            height: HEIGHT,
        };
        let mut c = camera;
        c.yaw = 0.0;
        c.pitch = STRAIGHT_DOWN;
        view.stand(&mut c, ground);
        (view, c)
    }

    /// Whether `camera` is still a view from above: one put somewhere else (gone to a thing, or
    /// into a dungeon) no longer looks straight down.
    #[must_use]
    pub fn holds(camera: &FlyCamera) -> bool {
        camera.pitch == STRAIGHT_DOWN
    }

    /// Stand `camera` over `ground`, the ground's height under it.
    pub fn stand(&self, camera: &mut FlyCamera, ground: f32) {
        camera.position.z = ground + self.height.max(ABOVE);
    }

    /// The wheel turned `notches` (away from the player positive): away shows less of the world,
    /// toward shows more.
    pub fn zoom(&mut self, notches: f32) {
        let scale = dereth_primitives::num::math::powf(ZOOM, notches);
        self.height = (self.height / scale).clamp(*HEIGHTS.start(), *HEIGHTS.end());
    }

    /// Slide `camera` along the ground for `dt` seconds with the movement keys `held`: forward
    /// north, right east.
    pub fn slide(&self, camera: &mut FlyCamera, held: Held, dt: f32) {
        let axis = |a: bool, b: bool| f32::from(u8::from(a)) - f32::from(u8::from(b));
        let step = self.height * SLIDE * dt;
        camera.position.x += axis(held.right, held.left) * step;
        camera.position.y += axis(held.forward, held.back) * step;
    }

    /// Leave: the camera it was entered from.
    #[must_use]
    pub fn leave(self) -> FlyCamera {
        self.back
    }
}

/// Slide `camera` as the pointer dragged from pixel `from` to pixel `to` of `view`, a view from
/// above: the ground drawn under `from` comes under `to`.
pub fn pan(view: &View, camera: &mut FlyCamera, from: (f32, f32), to: (f32, f32)) {
    // From above, every pixel's ray falls straight down from the same level, so how far apart
    // two rays start is how far apart the ground under them lies.
    let (a, b) = (view.ray(from.0, from.1), view.ray(to.0, to.1));
    camera.position.x -= b.origin.x - a.origin.x;
    camera.position.y -= b.origin.y - a.origin.y;
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view from above)
    use super::*;
    use crate::camera::RuntimeCamera as _;
    use dereth_client_contract::camera::ViewParams;
    use dereth_primitives::{Vec3, Viewport};

    /// Block (2, 3)'s south-west corner, in world meters.
    const ORIGIN: (f32, f32) = (2.0 * 192.0, 3.0 * 192.0);

    /// The view `camera` draws of block (2, 3), orthographically `height` meters tall, 800 by 600.
    fn view_of(camera: &FlyCamera, height: f32) -> View {
        let params = ViewParams {
            view: dereth_render::camera::view_from_frame(&camera.to_free((2, 3)).frame()),
            viewport: Viewport {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            ortho_height: Some(height),
            ..ViewParams::default()
        };
        View::new(&params, (2, 3))
    }

    fn flying() -> FlyCamera {
        FlyCamera::new(Vec3::new(ORIGIN.0 + 90.0, ORIGIN.1 + 60.0, 40.0), 0.7, -0.3)
    }

    #[test]
    fn entering_looks_straight_down_from_over_the_ground_and_leaving_gives_the_camera_back() {
        let before = flying();
        let (view, camera) = TopDown::enter(before, 12.0);
        assert!(TopDown::holds(&camera) && !TopDown::holds(&before));
        assert_eq!(camera.yaw, 0.0);
        assert_eq!(
            (camera.position.x, camera.position.y),
            (before.position.x, before.position.y)
        );
        assert_eq!(camera.position.z, 12.0 + HEIGHT.max(ABOVE));
        assert_eq!(camera.speed, before.speed);
        // Moved about in the meantime, leaving still gives back the camera it was entered from.
        let mut moved = camera;
        pan(
            &view_of(&camera, view.height),
            &mut moved,
            (100.0, 100.0),
            (300.0, 200.0),
        );
        assert_ne!(moved, camera);
        assert_eq!(view.leave(), before);
    }

    #[test]
    fn a_right_drag_slides_the_ground_under_the_pointer_by_the_distance_dragged() {
        let (view, mut camera) = TopDown::enter(flying(), 0.0);
        let drawn = view_of(&camera, view.height);
        // The ground at the pixel the drag starts from.
        let from = (300.0, 200.0);
        let r = drawn.ray(from.0, from.1);
        let t = (5.0 - r.origin.z) / r.dir.z;
        let ground = Vec3::new(r.origin.x + r.dir.x * t, r.origin.y + r.dir.y * t, 5.0);
        let before = camera.position;
        let to = (500.0, 260.0);
        pan(&drawn, &mut camera, from, to);
        // 250 meters over 600 pixels, the same across: 200 pixels right is 83.3 meters east
        // the world moved, and 60 down is 25 meters south.
        let per_pixel = view.height / 600.0;
        assert!(
            (camera.position.x - (before.x - 200.0 * per_pixel)).abs() < 0.01,
            "{camera:?}"
        );
        assert!(
            (camera.position.y - (before.y + 60.0 * per_pixel)).abs() < 0.01,
            "{camera:?}"
        );
        assert_eq!(camera.position.z, before.z);
        // Drawn from where it is now, that ground is under the pointer.
        let (x, y) = view_of(&camera, view.height).project(ground).unwrap();
        assert!(
            (x - to.0).abs() < 0.01 && (y - to.1).abs() < 0.01,
            "{x} {y}"
        );
    }

    #[test]
    fn the_wheel_shows_less_of_the_world_away_and_more_toward_within_its_bounds() {
        let (mut view, camera) = TopDown::enter(flying(), 0.0);
        view.zoom(1.0);
        assert!(
            (view.height - HEIGHT / ZOOM).abs() < 1e-3,
            "{}",
            view.height
        );
        view.zoom(-2.0);
        assert!(
            (view.height - HEIGHT * ZOOM).abs() < 1e-3,
            "{}",
            view.height
        );
        // What is drawn changes with it: a point 50 meters east of the middle is drawn farther
        // out when less of the world is shown.
        let p = Vec3::new(camera.position.x + 50.0, camera.position.y, 0.0);
        let (wide, _) = view_of(&camera, view.height).project(p).unwrap();
        view.zoom(3.0);
        let (close, _) = view_of(&camera, view.height).project(p).unwrap();
        assert!(close > wide + 1.0, "{close} {wide}");
        view.zoom(100.0);
        assert_eq!(view.height, *HEIGHTS.start());
        view.zoom(-100.0);
        assert_eq!(view.height, *HEIGHTS.end());
        // Showing more, the camera stands higher, above all of it.
        let mut c = camera;
        view.stand(&mut c, 20.0);
        assert_eq!(c.position.z, 20.0 + *HEIGHTS.end());
    }

    #[test]
    fn the_movement_keys_slide_the_view_along_the_ground_by_half_its_height_a_second() {
        let (view, camera) = TopDown::enter(flying(), 0.0);
        let step = view.height * SLIDE * 0.5;
        // Forward is north and left is west; up and down are not the view's, and it stays where
        // it stands.
        let mut c = camera;
        let held = Held {
            forward: true,
            left: true,
            up: true,
            ..Held::default()
        };
        view.slide(&mut c, held, 0.5);
        assert_eq!(c.position.x, camera.position.x - step);
        assert_eq!(c.position.y, camera.position.y + step);
        assert_eq!(c.position.z, camera.position.z);
        // Back is south and right is east.
        let mut c = camera;
        let held = Held {
            back: true,
            right: true,
            ..Held::default()
        };
        view.slide(&mut c, held, 0.5);
        assert_eq!(c.position.x, camera.position.x + step);
        assert_eq!(c.position.y, camera.position.y - step);
    }
}
