//! Behaviour: none (tooling: the world editor's view from above over the retail dats)
//! From above, the world is drawn orthographically and straight down: every pixel's ray falls
//! straight down, the wheel shows less of the world, a click selects the stone under the pointer,
//! a right drag slides the world under the pointer, and leaving gives back the flying camera.
//! Fixture: the sample world over Holtburg, its west standing stone (static 114, at 24, 24 on the
//! ground).

use dereth_input::host::HostEvent;
use dereth_input::keys::MouseButton;
use dereth_primitives::Vec3;
use lyceum_editor::app::{EditorApp, Selection};

use crate::{click, editor, gpu_lock, sample, stone_west, HOLTBURG};

fn pointer(ed: &mut EditorApp, at: (f32, f32)) {
    ed.queue(HostEvent::CursorMoved {
        x: f64::from(at.0),
        y: f64::from(at.1),
    });
}

fn right(ed: &mut EditorApp, pressed: bool) {
    ed.queue(HostEvent::MouseInput {
        button: MouseButton::Right,
        pressed,
    });
}

#[test]
fn from_above_a_click_selects_the_stone_a_right_drag_slides_it_and_leaving_gives_the_camera_back() {
    let _gpu = gpu_lock();
    let (_dir, world) = sample("editor-top-down");
    let mut ed = editor(&world);
    let stone = stone_west(&mut ed);
    let top = Vec3::new(stone.x, stone.y, stone.z + 1.5);
    let before = ed.camera;
    ed.toggle_top_down().unwrap();
    ed.frame();
    let view = ed.view().unwrap();
    let vp = view.viewport();
    #[allow(clippy::cast_precision_loss)]
    let (x0, y0, x1, y1) = (
        vp.x as f32 + 10.0,
        vp.y as f32 + 10.0,
        (vp.x + vp.width) as f32 - 10.0,
        (vp.y + vp.height) as f32 - 10.0,
    );
    for (x, y) in [(x0, y0), (x1, y1), (x0, y1)] {
        let dir = view.ray(x, y).dir;
        assert!(dir.z < -0.9999, "{dir:?} at {x}, {y}");
    }
    // The wheel away shows less of the world: the stone is drawn farther from the middle.
    let middle = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let off = |v: &lyceum_editor::view::View| {
        let p = v.project(top).unwrap();
        let (dx, dy) = (p.0 - middle.0, p.1 - middle.1);
        (dx * dx + dy * dy).sqrt()
    };
    let wide = off(&view);
    let height = ed.top_down.unwrap().height;
    pointer(&mut ed, middle);
    ed.queue(HostEvent::MouseWheel { notches: 6.0 });
    ed.frame();
    assert!(ed.top_down.unwrap().height < height * 0.3);
    let view = ed.view().unwrap();
    assert!(off(&view) > wide * 3.0, "{} {wide}", off(&view));
    // A click on it selects it.
    let at = view.project(top).unwrap();
    click(&mut ed, at);
    assert_eq!(
        ed.selection,
        Some(Selection::Static {
            landblock: HOLTBURG,
            index: 114
        })
    );
    // A right drag from it carries it with the pointer.
    let to = (at.0 + 60.0, at.1 + 40.0);
    pointer(&mut ed, at);
    right(&mut ed, true);
    ed.frame();
    pointer(&mut ed, to);
    ed.frame();
    right(&mut ed, false);
    ed.frame();
    let now = ed.view().unwrap().project(top).unwrap();
    assert!(
        (now.0 - to.0).abs() < 0.5 && (now.1 - to.1).abs() < 0.5,
        "{now:?} {to:?}"
    );
    // Leaving gives back the camera it was entered from, drawn in perspective again.
    ed.toggle_top_down().unwrap();
    ed.frame();
    assert_eq!(ed.camera, before);
    assert!(ed.top_down.is_none());
    let dir = ed.view().unwrap().ray(x0, y0).dir;
    assert!(dir.z > -0.99, "{dir:?}");
}
