//! What a press of the pointer finds by a body's box.

use auberean_draw::cull::{box_cull, Frustum, Sight};
use auberean_draw::scene::Cull;
use auberean_primitives::Vec3;
use auberean_scene::seen::{
    body_shown, box_in_view, check_object_selection, select, selection_bounds, Seen, SeenBody,
    SeenCamera, Selectable,
};

fn camera() -> SeenCamera {
    SeenCamera {
        position: Vec3::new(0.0, 0.0, 0.0),
        heading: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_y: 90.0,
        near: 0.1,
    }
}

fn body_at(y: f32) -> SeenBody {
    SeenBody {
        id: 1,
        origin: Vec3::new(0.0, y, 0.0),
        heading: 0.0,
        bounds: None,
        faded: false,
        drawn_at: None,
        shown: true,
    }
}

fn cube(half: f32) -> (Vec3, Vec3) {
    (Vec3::new(-half, -half, -half), Vec3::new(half, half, half))
}

/// A body drawn in front of the camera has a place on the screen, the middle of its box; one
/// behind the camera or not drawn has none.
///
/// Behaviour: desktop.world.a-body-drawn-has-a-place-on-the-screen
#[test]
fn a_body_drawn_has_a_place_on_the_screen() {
    let seen = Seen {
        camera: Some(camera()),
        bodies: vec![
            SeenBody {
                bounds: Some(cube(1.0)),
                ..body_at(10.0)
            },
            SeenBody {
                id: 2,
                bounds: Some((Vec3::new(4.0, -1.0, -1.0), Vec3::new(6.0, 1.0, 1.0))),
                ..body_at(5.0)
            },
            SeenBody {
                id: 3,
                ..body_at(-10.0)
            },
        ],
        ..Seen::default()
    };
    assert_eq!(seen.place_on_screen(1, 800.0, 800.0), Some((400.0, 400.0)));
    let (x, y) = seen.place_on_screen(2, 800.0, 800.0).unwrap();
    assert_eq!(
        (x, y),
        (800.0, 400.0),
        "the middle of its box, 5 m to the side at 5 m"
    );
    assert_eq!(
        seen.place_on_screen(3, 800.0, 800.0),
        None,
        "behind the camera"
    );
    assert_eq!(seen.place_on_screen(4, 800.0, 800.0), None, "not drawn");
}

/// A body's box lies under the pointer when one of its corners stands on the screen and its square
/// of clip space meets the pointer's; a box whose every corner lies off the screen is not found,
/// however much of the screen it fills. Its depth is that of its deepest corner.
///
/// Behaviour: desktop.world.a-press-finds-a-box-with-a-corner-on-the-screen
#[test]
fn a_press_finds_a_box_only_with_a_corner_on_the_screen() {
    let c = camera();
    let screen = (800.0, 800.0);
    let middle = selection_bounds(screen, (400.0, 400.0));
    let near = check_object_selection(&c, &body_at(10.0), cube(1.0), 1.0, middle);
    let far = check_object_selection(&c, &body_at(20.0), cube(1.0), 1.0, middle);
    assert!(near.is_some() && far.is_some(), "under the middle");
    assert!(near < far, "the nearer box reaches less deep");
    assert_eq!(
        check_object_selection(
            &c,
            &body_at(10.0),
            cube(1.0),
            1.0,
            selection_bounds(screen, (40.0, 40.0))
        ),
        None,
        "not under a corner of the screen"
    );
    assert_eq!(
        check_object_selection(
            &c,
            &body_at(10.0),
            (
                Vec3::new(-100.0, -1.0, -100.0),
                Vec3::new(100.0, 1.0, 100.0)
            ),
            1.0,
            middle
        ),
        None,
        "a wall filling the screen, every corner off it"
    );
}

/// The pointer selects from the pixel up and to the left of it to that one, each by its corner,
/// half a pixel in: the clip square a press in the middle of a 100 by 100 screen selects.
///
/// Behaviour: desktop.world.a-press-finds-a-box-with-a-corner-on-the-screen
#[test]
fn the_pointer_selects_the_pixel_up_and_to_the_left_of_it() {
    let (min_x, min_y, max_x, max_y) = selection_bounds((100.0, 100.0), (50.0, 50.0));
    let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
    assert!(near(min_x, -0.03) && near(max_x, -0.01), "{min_x} {max_x}");
    assert!(near(min_y, -0.01) && near(max_y, 0.01), "{min_y} {max_y}");
}

/// A frame inside shows a body when one of its draws is shown: it stands in a cell the walk from
/// the camera's cell reached, and its box (twice its size) meets a view that cell was entered by.
/// One in a cell the walk never reached (behind the walls of another room) is not shown, though
/// it stands before the camera and in its view; one past its visible distance, with nothing near
/// enough to draw, is shown by the box it would fill. A frame that draws everything shows every
/// body.
///
/// Behaviour: desktop.world.a-body-is-drawn-when-the-frame-shows-its-cell-and-its-box
#[test]
fn a_body_is_drawn_when_the_frame_shows_its_cell_and_its_box() {
    let v = |x: f32, y: f32, z: f32| dereth_primitives::Vec3::new(x, y, z);
    // The camera at the block's corner looking north, its view 90 degrees across and high.
    let view = Frustum::camera(
        v(0.0, 0.0, 1.0),
        v(1.0, 0.0, 0.0),
        v(0.0, 1.0, 0.0),
        v(0.0, 0.0, 1.0),
        90.0,
        90.0,
        0.1,
    );
    let mut sight = Sight {
        block: Some((0x40, 0x40)),
        ..Sight::default()
    };
    sight.drawn.insert(0x0105);
    sight.entered.insert(0x0105, vec![view]);
    let cell = |low: u32| 0x4040_0000 | low;
    let ahead = (Vec3::new(-0.5, 9.5, 0.0), Vec3::new(0.5, 10.5, 2.0));
    let behind = (Vec3::new(-0.5, -10.5, 0.0), Vec3::new(0.5, -9.5, 2.0));
    let cull = |low: u32, (lo, hi): (Vec3, Vec3)| box_cull(cell(low), &[], lo, hi);
    assert!(
        body_shown(Some(&sight), [cull(0x0105, ahead)], None),
        "in a cell reached, before the camera"
    );
    assert!(
        !body_shown(Some(&sight), [cull(0x0105, behind)], None),
        "in a cell reached, behind the camera"
    );
    assert!(
        !body_shown(Some(&sight), [cull(0x0106, ahead)], None),
        "before the camera in a cell the walk never reached"
    );
    assert!(
        body_shown(Some(&sight), [cull(0x0106, ahead), Cull::Never], None),
        "one of its draws shown"
    );
    assert!(
        body_shown(Some(&sight), [], Some(cull(0x0105, ahead))),
        "nothing near enough to draw, filling a box in view"
    );
    assert!(
        !body_shown(Some(&sight), [], Some(cull(0x0106, ahead))),
        "nothing near enough to draw, in a cell never reached"
    );
    assert!(body_shown(Some(&sight), [], None), "nothing to cull it by");
    assert!(
        body_shown(None, [cull(0x0106, ahead)], None),
        "a frame that draws everything"
    );
}

/// A wall two meters across standing `y` meters north of the camera, facing it.
fn wall_at(y: f32) -> auberean_draw::scene::ObjectBatch {
    use auberean_draw::material::{d3d, DrawLayer};
    use auberean_draw::mesh::MeshVertex;
    let corner = |x: f32, z: f32| MeshVertex {
        position: [x, y, z],
        ..MeshVertex::default()
    };
    auberean_draw::scene::ObjectBatch {
        vertices: std::sync::Arc::new(vec![
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ]),
        posed: None,
        played: None,
        indices: std::sync::Arc::new(vec![0, 1, 2, 0, 2, 3]),
        transform: auberean_world::math::Mat4::IDENTITY,
        layer: DrawLayer {
            stages: Vec::new(),
            source_blend: d3d::BLEND_ONE,
            dest_blend: d3d::BLEND_ZERO,
            depth_test: 4,
            depth_write: true,
            cull: d3d::CULL_NONE,
            alpha_test: false,
            alpha_ref: 0.0,
            tests_alpha: false,
            switches: 0,
            ambient: auberean_world::color::Color::WHITE,
            diffuse: auberean_world::color::Color::WHITE,
            specular: auberean_world::color::Color::BLACK,
            specular_power: 0.0,
            pixel_program: None,
            light_variants: Vec::new(),
            motion: None,
        },
        tint: auberean_world::color::Color::WHITE,
        points: auberean_draw::scene::PointLights::NONE,
        mesh_type: 0,
        shade: None,
        outside: false,
        cull: Cull::Never,
        mesh: 0,
        casts_volume: false,
        caster: None,
        seen_through: false,
        kept_by: None,
        anchor: None,
        step: None,
        visible: None,
        block: None,
        far: false,
        ground: None,
        lod: None,
    }
}

/// A press falls only on a body the frame showed: of two bodies under the pointer, one behind the
/// other, the nearer is chosen while the frame showed it, and the farther once the frame showed
/// only that one (the nearer behind the walls of another room); with neither shown, none is.
///
/// Behaviour: desktop.world.a-press-falls-only-on-a-body-the-frame-showed
#[test]
fn a_press_falls_only_on_a_body_the_frame_showed() {
    let batches = vec![wall_at(10.0), wall_at(20.0)];
    let drawn = vec![(1, 0..1), (2, 1..2)];
    let bodies = |near: bool, far: bool| {
        vec![
            SeenBody {
                shown: near,
                ..body_at(10.0)
            },
            SeenBody {
                id: 2,
                shown: far,
                ..body_at(20.0)
            },
        ]
    };
    let press = |bodies: &[SeenBody]| {
        select(
            &camera(),
            (800.0, 800.0),
            (400.0, 400.0),
            &batches,
            &drawn,
            bodies,
            |_| Selectable::Yes,
        )
    };
    assert_eq!(
        press(&bodies(true, true)),
        Some(1),
        "the nearer, both shown"
    );
    assert_eq!(press(&bodies(false, true)), Some(2), "the one shown");
    assert_eq!(press(&bodies(false, false)), None, "neither shown");
}

/// With the camera on the land, a body standing on it is drawn when its box, twice its size about
/// its middle, meets the camera's view: one ahead is, one just past the view's side whose doubled
/// box still reaches into it is, and one behind the camera or far off to the side is not.
///
/// Behaviour: desktop.world.a-body-on-the-land-is-drawn-when-its-box-meets-the-view
#[test]
fn a_body_on_the_land_is_drawn_when_its_box_meets_the_view() {
    let v = |x: f32, y: f32, z: f32| dereth_primitives::Vec3::new(x, y, z);
    // The camera at the block's corner looking north, its view 90 degrees across and high: its
    // sides run along x = y and x = -y.
    let view = Frustum::camera(
        v(0.0, 0.0, 1.0),
        v(1.0, 0.0, 0.0),
        v(0.0, 1.0, 0.0),
        v(0.0, 0.0, 1.0),
        90.0,
        90.0,
        0.1,
    );
    let at = |x: f32, y: f32| {
        (
            Vec3::new(x - 0.5, y - 0.5, 0.0),
            Vec3::new(x + 0.5, y + 0.5, 2.0),
        )
    };
    assert!(box_in_view(&view, at(0.0, 10.0)), "ahead");
    assert!(
        box_in_view(&view, at(11.2, 10.0)),
        "past the side, its doubled box reaching in"
    );
    assert!(!box_in_view(&view, at(13.0, 10.0)), "farther past the side");
    assert!(!box_in_view(&view, at(0.0, -10.0)), "behind the camera");
}
