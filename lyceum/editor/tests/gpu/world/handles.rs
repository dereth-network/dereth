//! Behaviour: none (tooling: the world editor's move handles and moves over the retail dats)
//! The move handles point along the selected static's own axes unless the world's are chosen, and
//! the selection is put at the point under the pointer or at the camera, each as one step.
//! Fixture: the sample world over Holtburg, its west standing stone (static 114, at 24, 24 on the
//! ground, facing 30 degrees) selected.

use dereth_input::host::HostEvent;
use dereth_input::keys::MouseButton;
use dereth_primitives::Vec3;
use lyceum_editor::app::{EditorApp, Selection};
use lyceum_editor::gizmo::Handle;
use lyceum_foundry::pick;

use crate::{click, editor, gpu_lock, sample, stone_west, HOLTBURG};

const STONE: usize = 114;

fn stone_at(ed: &EditorApp) -> Vec3 {
    ed.session.statics(HOLTBURG).unwrap().objects[STONE]
        .frame
        .origin
}

fn select_stone(ed: &mut EditorApp) {
    ed.selection = Some(Selection::Static {
        landblock: HOLTBURG,
        index: STONE,
    });
}

fn key(ed: &mut EditorApp, name: &str) {
    ed.step(&lyceum_editor::script::Step {
        key: Some(name.into()),
        ..Default::default()
    })
    .unwrap();
    ed.frame();
}

#[test]
fn a_drag_along_the_stones_own_forward_arrow_moves_it_along_its_heading() {
    let _gpu = gpu_lock();
    let (_dir, world) = sample("editor-local-axes");
    let mut ed = editor(&world);
    assert!(ed.panels.local_axes, "the handles' own axes at first");
    let stone = stone_west(&mut ed);
    let at = ed
        .view()
        .unwrap()
        .project(Vec3::new(stone.x, stone.y, stone.z + 1.5))
        .unwrap();
    click(&mut ed, at);
    let h = ed.handles().unwrap();
    let tip = h.arrows.iter().find(|(k, _)| *k == Handle::Y).unwrap().1;
    let along = |t: f32| {
        (
            h.origin.0 + (tip.0 - h.origin.0) * t,
            h.origin.1 + (tip.1 - h.origin.1) * t,
        )
    };
    let (from, to) = (along(0.6), along(1.4));
    for (p, press) in [
        (from, Some(true)),
        (along(1.0), None),
        (to, None),
        (to, Some(false)),
    ] {
        ed.queue(HostEvent::CursorMoved {
            x: f64::from(p.0),
            y: f64::from(p.1),
        });
        if let Some(pressed) = press {
            ed.queue(HostEvent::MouseInput {
                button: MouseButton::Left,
                pressed,
            });
        }
        ed.frame();
    }
    let o = stone_at(&ed);
    let (dx, dy) = (o.x - 24.0, o.y - 24.0);
    let len = (dx * dx + dy * dy).sqrt();
    assert!(len > 0.3, "it moved: {o:?}");
    // Forward for a stone facing 30 degrees east of north.
    let (sin, cos) = (
        dereth_primitives::num::math::sinf(30f32.to_radians()),
        dereth_primitives::num::math::cosf(30f32.to_radians()),
    );
    assert!(
        (dx / len - sin).abs() < 0.01 && (dy / len - cos).abs() < 0.01,
        "along its heading: {o:?}"
    );
    let ground = ed.session.ground(HOLTBURG, o.x, o.y).unwrap();
    assert!((o.z - ground).abs() < 0.01, "on the ground still: {o:?}");
    assert_eq!(ed.session.history(), (1, 0), "one drag is one step");
    // L chooses the world's axes: the forward arrow then points north.
    key(&mut ed, "axes");
    assert!(!ed.panels.local_axes);
    let h = ed.handles().unwrap();
    let north = ed
        .view()
        .unwrap()
        .project(Vec3::new(
            pick::block_origin(HOLTBURG).x + o.x,
            pick::block_origin(HOLTBURG).y + o.y + 1.0,
            pick::block_origin(HOLTBURG).z + o.z,
        ))
        .unwrap();
    let tip = h.arrows.iter().find(|(k, _)| *k == Handle::Y).unwrap().1;
    let (a, b) = (
        (north.0 - h.origin.0, north.1 - h.origin.1),
        (tip.0 - h.origin.0, tip.1 - h.origin.1),
    );
    let length = |v: (f32, f32)| (v.0 * v.0 + v.1 * v.1).sqrt();
    let cross = (a.0 * b.1 - a.1 * b.0) / (length(a) * length(b));
    assert!(cross.abs() < 0.02, "drawn toward north: {a:?} {b:?}");
}

#[test]
fn a_static_moved_to_the_camera_stands_on_the_ground_below_it_as_one_undo_step() {
    let _gpu = gpu_lock();
    let (_dir, world) = sample("editor-to-camera");
    let mut ed = editor(&world);
    let z = ed.session.ground(HOLTBURG, 60.0, 60.0).unwrap();
    ed.look_at(HOLTBURG, Vec3::new(60.0, 60.0, z + 1.5), 10.0, -40.0, -25.0);
    for _ in 0..3 {
        ed.frame();
    }
    select_stone(&mut ed);
    // The inspector laid out for it before the key.
    ed.frame();
    let o = pick::block_origin(HOLTBURG);
    let eye = ed.eye();
    let (x, y) = (eye.x - o.x, eye.y - o.y);
    key(&mut ed, "to_camera");
    let at = stone_at(&ed);
    assert!(
        (at.x - x).abs() < 0.01 && (at.y - y).abs() < 0.01,
        "{at:?} under the camera at {x}, {y}: {}",
        ed.panels.message
    );
    let ground = ed.session.ground(HOLTBURG, at.x, at.y).unwrap();
    assert!(
        (at.z - ground).abs() < 0.01,
        "on the ground below it, not at its height: {at:?}"
    );
    assert!(eye.z - o.z > ground + 1.0, "the camera is over the ground");
    assert_eq!(ed.session.history(), (1, 0), "one step");
    key(&mut ed, "undo");
    let back = stone_at(&ed);
    assert!(
        (back.x - 24.0).abs() < 1e-3 && (back.y - 24.0).abs() < 1e-3,
        "{back:?}"
    );
}

#[test]
fn a_static_moved_here_stands_on_the_ground_under_the_pointer() {
    let _gpu = gpu_lock();
    let (_dir, world) = sample("editor-move-here");
    let mut ed = editor(&world);
    stone_west(&mut ed);
    select_stone(&mut ed);
    let o = pick::block_origin(HOLTBURG);
    let ground = ed.session.ground(HOLTBURG, 30.0, 16.0).unwrap();
    let p = ed
        .view()
        .unwrap()
        .project(Vec3::new(o.x + 30.0, o.y + 16.0, o.z + ground))
        .unwrap();
    ed.queue(HostEvent::CursorMoved {
        x: f64::from(p.0),
        y: f64::from(p.1),
    });
    ed.frame();
    key(&mut ed, "move_here");
    let at = stone_at(&ed);
    assert!(
        (at.x - 30.0).abs() < 0.1 && (at.y - 16.0).abs() < 0.1,
        "{at:?}, {}",
        ed.panels.message
    );
    let ground = ed.session.ground(HOLTBURG, at.x, at.y).unwrap();
    assert!((at.z - ground).abs() < 0.01, "on the ground: {at:?}");
    assert_eq!(ed.session.history(), (1, 0), "one step");
}
