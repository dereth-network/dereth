use super::meter::{attr, direction, Meter, CHILD_IMAGE};
use crate::region::Box2D;
use crate::ElementId;

/// The meter fill uses the client's four-arm direction switch, evaluated on the box
/// the retail `0x21000005` gives the health bar's fill child `0x00000002` — 150 x 16,
/// read off the live tree decoded from `client_local_English.dat`.
///
/// The proportion is the whole point: a meter at 22/30 must show 22/30 of its width, not "not
/// zero". `fixtures/packet-captures/first-login-walk-jump.jsonl` is where 22/30 comes from — the stamina the
/// recorded ACE server sent after the player jumped.
#[test]
fn the_fill_is_clipped_to_its_own_fraction_of_the_box() {
    let box_ = Box2D::new(325, 5, 474, 20); // 150 wide, 16 high
    let clip = |l: f32| {
        let m = Meter {
            position: l,
            ..Meter::default()
        };
        m.child_clip(CHILD_IMAGE, box_)
    };
    // Direction 1 is the constructor's default and what the three vitals bars use.
    assert_eq!(
        clip(1.0),
        Some(box_),
        "a full meter shows the whole graphic"
    );
    assert_eq!(clip(0.5).unwrap().width(), 75);
    assert_eq!(
        clip(0.5).unwrap().x0,
        box_.x0,
        "it grows from the left edge"
    );
    // 22/30: the stamina in first-login-walk-jump after the jump.
    assert_eq!(clip(22.0 / 30.0).unwrap().width(), 110);
    assert_eq!(clip(28.0 / 30.0).unwrap().width(), 140);
    // Empty is *invalid*, which is how `draw_region` drops the fill entirely.
    assert!(!clip(0.0).unwrap().is_valid());
    // `cur > max` happens on a live ACE server (early-inventory-and-casting reaches mana
    // 111/100) and neither the client nor this clamps the ratio; the intersection with the
    // child's own box does.
    assert_eq!(clip(1.11), Some(box_));
}

/// Oracle: the same switch's other three arms.
#[test]
fn each_direction_grows_the_fill_from_its_own_edge() {
    let box_ = Box2D::new(0, 0, 99, 39); // 100 x 40
    let at = |d: u32, l: f32| {
        Meter {
            position: l,
            direction: d,
            ..Meter::default()
        }
        .child_clip(CHILD_IMAGE, box_)
    };
    assert_eq!(at(direction::LEFT, 0.25), Some(Box2D::new(0, 0, 24, 39)));
    assert_eq!(at(direction::TOP, 0.25), Some(Box2D::new(0, 0, 99, 9)));
    assert_eq!(at(direction::RIGHT, 0.25), Some(Box2D::new(75, 0, 99, 39)));
    assert_eq!(at(direction::BOTTOM, 0.25), Some(Box2D::new(0, 30, 99, 39)));
    // …and the bottom arm's y0 is `y0 + h*(1-l)`, i.e. 30, with the full width kept.
    let b = at(direction::BOTTOM, 0.25).unwrap();
    assert_eq!((b.x0, b.x1, b.y0, b.y1), (0, 99, 30, 39));
    // An unrecognised direction narrows nothing, as the switch's default does.
    assert_eq!(at(0, 0.25), None);
    assert_eq!(at(5, 0.25), None);
}

/// Oracle: the child draw's guard — the child image is the id-2 descendant, the `0x68`
/// arm draws the child unclipped, and a frame meter has no child image at all.
#[test]
fn only_the_id_2_child_of_a_clipping_meter_is_narrowed() {
    let box_ = Box2D::new(0, 0, 99, 15);
    let m = Meter {
        position: 0.5,
        ..Meter::default()
    };
    assert!(m.child_clip(CHILD_IMAGE, box_).is_some());
    assert_eq!(
        m.child_clip(ElementId(0x1000_00E7), box_),
        None,
        "the trough is never clipped"
    );
    assert_eq!(
        m.child_clip(ElementId(0x1000_00EB), box_),
        None,
        "nor the label"
    );
    let moved = Meter {
        position: 0.5,
        move_fill: true,
        ..Meter::default()
    };
    assert_eq!(
        moved.child_clip(CHILD_IMAGE, box_),
        None,
        "0x68 moves the child instead"
    );
    let framed = Meter {
        position: 0.5,
        frame_meter: true,
        ..Meter::default()
    };
    assert_eq!(
        framed.child_clip(CHILD_IMAGE, box_),
        None,
        "a frame meter has no child image"
    );
}

/// Oracle: the meter's constructor and its member initialisers.
#[test]
fn the_constructed_meter_is_the_clients_constructed_meter() {
    let m = Meter::default();
    assert_eq!(m.direction, direction::LEFT, "the direction starts at 1");
    assert_eq!(m.current_frame, -1);
    assert!(!m.frame_meter && !m.animating);
    assert_eq!(
        m.anim_start_time, -1.0,
        "the animation start time starts at -1.0"
    );
    assert_eq!(m.anim_end_time, -1.0);
    assert_eq!(m.position, 0.0);
}

// ---------------------------------------------------------------------------------------------
// the goal position
// ---------------------------------------------------------------------------------------------

/// The data-patch screen's connect vial as its layout authors it: a 325 x 46 meter at (40, 514)
/// with its fill as the direct child id 2, and no smooth movement, duration or direction.
const VIAL: crate::ElementId = crate::ElementId(0x1000_041E);
const VIAL_BOX: Box2D = Box2D {
    x0: 40,
    y0: 514,
    x1: 364,
    y1: 559,
};

fn vial(ui: &mut crate::UiSystem) -> crate::ElemHandle {
    use crate::factory::ty;
    use crate::tests::{build, desc, layout};
    let mut m = desc(VIAL.0, ty::METER.0, 40, 514, 325, 46);
    m.children
        .insert(CHILD_IMAGE, desc(CHILD_IMAGE.0, ty::FIELD.0, 0, 0, 325, 46));
    let h = build(ui, &layout(0x2100_0000, vec![m]), VIAL);
    ui.initialize_tree(h);
    ui.register_for_element_messages(h, crate::ListenerId::External(1));
    h
}

/// How many columns of the fill the draw shows: the meter's own child clip, which is what the
/// draw hands the fill.
fn shown(ui: &crate::UiSystem, meter: crate::ElemHandle) -> i32 {
    let b = ui
        .node(meter)
        .and_then(|n| n.behaviour.as_ref())
        .expect("a live meter");
    crate::Element::child_clip(&**b, CHILD_IMAGE, VIAL_BOX)
        .filter(Box2D::is_valid)
        .map_or(0, |c| c.width())
}

/// The position attribute, `0x69`, read as the client reads it: absent is `0.0`.
fn position(ui: &crate::UiSystem, meter: crate::ElemHandle) -> f32 {
    ui.node(meter)
        .and_then(|n| n.merged_properties().get_float(attr::POSITION))
        .unwrap_or(0.0)
}

/// The element messages the meter raised since the last call.
fn raised(ui: &mut crate::UiSystem) -> Vec<u32> {
    ui.drain_outbox()
        .into_iter()
        .filter_map(|d| match d {
            crate::msg::Delivery::Element { msg, .. } => Some(msg.id.0),
            _ => None,
        })
        .collect()
}

/// Oracle: the meter's attribute setter. Without smooth movement a goal is written straight to
/// the position, so the vial shows the level the moment it is set: empty at 0, a quarter of its
/// width at 0.25, all of it at 1.0. A position that moves raises `0x2D`, and one at the goal
/// raises `0x2E`.
#[test]
fn a_goal_without_smooth_movement_moves_the_position_there_at_once() {
    let mut ui = crate::UiSystem::new((800, 600));
    let m = vial(&mut ui);
    assert_eq!(shown(&ui, m), 0, "a new meter is empty");
    raised(&mut ui);

    ui.set_attribute_float(m, attr::GOAL_POSITION, 1.0);
    assert_eq!(position(&ui, m), 1.0);
    assert_eq!(shown(&ui, m), 325, "a full vial shows all of its fill");
    assert_eq!(
        raised(&mut ui),
        vec![0x2D, 0x2E],
        "it moved, and it is at the goal"
    );

    ui.set_attribute_float(m, attr::GOAL_POSITION, 0.25);
    assert_eq!(position(&ui, m), 0.25);
    assert_eq!(shown(&ui, m), 81, "a quarter of 325 columns");

    // The same goal again moves nothing, and the meter is still at its goal.
    raised(&mut ui);
    ui.set_attribute_float(m, attr::GOAL_POSITION, 0.25);
    assert_eq!(raised(&mut ui), vec![0x2E]);

    ui.set_attribute_float(m, attr::GOAL_POSITION, 0.0);
    assert_eq!(shown(&ui, m), 0, "and back to empty");
}

/// Oracle: the meter's animation start and its frame-tick step. With smooth movement and a
/// duration, a goal starts a move from the current position and each frame tick puts the
/// position on the straight line between the two at the UI clock's time -- not on the UI's easing
/// curve. The last step lands exactly on the goal and the meter stops listening to the tick. A
/// new goal mid-move starts again from where the meter is.
#[test]
fn a_goal_with_smooth_movement_moves_in_a_straight_line_over_its_duration() {
    let mut ui = crate::UiSystem::new((800, 600));
    let m = vial(&mut ui);
    let mut pump = crate::NullInputPump;
    ui.set_attribute_bool(m, attr::SMOOTH_MOVEMENT, true);
    ui.set_attribute_float(m, attr::SMOOTH_MOVEMENT_DURATION, 2.0);
    let ticking = |ui: &crate::UiSystem| {
        ui.global_message_listeners(crate::msg::global::TICK)
            .contains(&crate::ListenerId::Element(m))
    };

    ui.use_time(dereth_primitives::LocalTime(10.0), &mut pump);
    ui.set_attribute_float(m, attr::GOAL_POSITION, 1.0);
    assert_eq!(position(&ui, m), 0.0, "setting the goal does not jump");
    assert!(ticking(&ui), "a moving meter listens to the frame tick");

    ui.use_time(dereth_primitives::LocalTime(10.5), &mut pump);
    assert!(
        (position(&ui, m) - 0.25).abs() < 1e-6,
        "a quarter of the way"
    );
    assert_eq!(shown(&ui, m), 81);
    ui.use_time(dereth_primitives::LocalTime(11.0), &mut pump);
    assert!((position(&ui, m) - 0.5).abs() < 1e-6, "half way");

    // A new goal mid-move: from 0.5 down to 0.0 over a fresh two seconds.
    ui.set_attribute_float(m, attr::GOAL_POSITION, 0.0);
    ui.use_time(dereth_primitives::LocalTime(12.0), &mut pump);
    assert!((position(&ui, m) - 0.25).abs() < 1e-6, "half way back");
    raised(&mut ui);

    // Just past the end: the step lands on the goal, not beyond it.
    ui.use_time(dereth_primitives::LocalTime(13.25), &mut pump);
    assert_eq!(position(&ui, m), 0.0);
    assert_eq!(shown(&ui, m), 0);
    assert_eq!(
        raised(&mut ui),
        vec![0x2D, 0x2E],
        "it moved, and it arrived"
    );
    // Leaving the tick table is applied at the top of the next frame.
    ui.use_time(dereth_primitives::LocalTime(13.5), &mut pump);
    assert!(!ticking(&ui), "a meter at rest stops listening");
}

/// Oracle: the animation start's duration test. Smooth movement with no duration (no shipped
/// meter has one, and the attribute has no default) moves nothing at all, now or later.
#[test]
fn a_goal_with_smooth_movement_and_no_duration_moves_nothing() {
    let mut ui = crate::UiSystem::new((800, 600));
    let m = vial(&mut ui);
    let mut pump = crate::NullInputPump;
    ui.set_attribute_bool(m, attr::SMOOTH_MOVEMENT, true);
    ui.use_time(dereth_primitives::LocalTime(1.0), &mut pump);
    ui.set_attribute_float(m, attr::GOAL_POSITION, 1.0);
    ui.use_time(dereth_primitives::LocalTime(2.0), &mut pump);
    ui.use_time(dereth_primitives::LocalTime(60.0), &mut pump);
    assert_eq!(shown(&ui, m), 0);
    assert!(!ui
        .global_message_listeners(crate::msg::global::TICK)
        .contains(&crate::ListenerId::Element(m)));
}
