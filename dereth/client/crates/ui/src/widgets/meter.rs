use super::*;
use crate::region::Box2D;

/// The meter's initialisation finds its child image, element id 2, recursively.
///
/// The lookup is recursive, but the child draw only ever compares it against a **direct**
/// child, so a meter whose id-2 element were a grandchild would clip nothing. Every shipped
/// meter has it as a direct child.
pub const CHILD_IMAGE: crate::ElementId = crate::ElementId(2);

/// The fill direction, attribute `0x6F` — which edge the fill grows from.
pub mod direction {
    /// Fill from the left: the child keeps `x0 ..= x0 + w*position - 1`.
    pub const LEFT: u32 = 1;
    /// Fill from the top.
    pub const TOP: u32 = 2;
    /// Fill from the right: `x0` moves in by `w*(1 - position)`.
    pub const RIGHT: u32 = 3;
    /// Fill from the bottom.
    pub const BOTTOM: u32 = 4;
}

/// The meter attributes this widget reads, as named in `MasterProperty`.
pub mod attr {
    /// `0x66 UICore_Meter_goal_position`.
    pub const GOAL_POSITION: u32 = 0x66;
    /// `0x67 UICore_Meter_frame_meter`.
    pub const FRAME_METER: u32 = 0x67;
    /// `0x68 UICore_Meter_move_fill`.
    pub const MOVE_FILL: u32 = 0x68;
    /// `0x69 UICore_Meter_position`.
    pub const POSITION: u32 = 0x69;
    /// `0x6A UICore_Meter_smooth_movement`.
    pub const SMOOTH_MOVEMENT: u32 = 0x6A;
    /// `0x6B UICore_Meter_smooth_movement_duration`, in seconds.
    pub const SMOOTH_MOVEMENT_DURATION: u32 = 0x6B;
    /// `0x6F UICore_Meter_child_direction`.
    pub const CHILD_DIRECTION: u32 = 0x6F;
}

/// How far a position write must move the meter before it says so, and how near the goal it
/// must land to have reached it.
const EPSILON: f32 = 0.0002;

#[derive(Debug)]
pub struct Meter {
    /// The displayed position, 0..1. `position` is the attribute itself (`0x69`); the client
    /// re-reads it as a float attribute on every draw, and this mirror is written wherever
    /// `0x69` is, so the draw path needs no property lookup.
    pub position: f32,
    /// The position the meter last announced with element message `0x2D`.
    pub old_position: f32,
    pub anim_start_pos: f32,
    pub anim_end_pos: f32,
    pub anim_start_time: f64,
    pub anim_end_time: f64,
    pub animating: bool,
    /// Frame-meter mode — index a strip instead of revealing a child.
    pub frame_meter: bool,
    /// Attribute `0x68` `UICore_Meter_move_fill`.
    pub move_fill: bool,
    pub current_frame: i32,
    pub frame_count: i32,
    /// The fill direction. The constructor sets **1**, and attribute `0x6F` has no
    /// default in the retail `MasterProperty`, so a meter that declares none fills leftwards —
    /// which is what the three vitals bars do.
    pub direction: u32,
}

impl Default for Meter {
    /// Behavior: the members it sets by hand.
    fn default() -> Self {
        Self {
            position: 0.0,
            old_position: 0.0,
            anim_start_pos: 0.0,
            anim_end_pos: 0.0,
            anim_start_time: -1.0,
            anim_end_time: -1.0,
            animating: false,
            frame_meter: false,
            move_fill: false,
            current_frame: -1,
            frame_count: 0,
            direction: direction::LEFT,
        }
    }
}

pub fn create(_l: &crate::LayoutDesc, _d: &crate::ElementDesc) -> Box<dyn Element> {
    Box::new(Meter::default())
}

/// A float attribute as the client's getter reads it: the element's merged properties, then
/// `0.0` (no meter attribute has a `MasterProperty` default).
fn float_attr(ui: &UiSystem, me: ElemHandle, id: u32) -> f32 {
    ui.node(me)
        .and_then(|n| n.merged_properties().get_float(id))
        .unwrap_or(0.0)
}

impl Meter {
    /// Behavior: setting the goal position, attribute `0x66`.
    ///
    /// ```text
    /// if bool attribute 0x6A (smooth movement):
    ///     if animating: stop, and unregister from global message 3
    ///     start_animation
    /// else:
    ///     float attribute 0x69 = goal                 // the position, at once
    /// ```
    ///
    /// The data-patch screen's two vials are written this way and carry no `0x6A`, so each jumps
    /// to its level the moment it is set. No shipped layout gives a meter a `0x6B`, so on the
    /// meters that do carry `0x6A` a goal would move nothing; their screens write `0x69` instead.
    pub fn set_goal_position(&mut self, ui: &mut UiSystem, me: ElemHandle, goal: f32) {
        let smooth = ui
            .node(me)
            .and_then(|n| n.merged_properties().get_bool(attr::SMOOTH_MOVEMENT))
            .unwrap_or(false);
        if smooth {
            if self.animating {
                self.animating = false;
                ui.want_tick(me, false);
            }
            self.start_animation(ui, me);
            return;
        }
        self.write_position(ui, me, goal);
    }

    /// Behavior: the start of a smooth move to the goal.
    ///
    /// ```text
    /// if animating: return
    /// d = float attribute 0x6B                        // absent: 0
    /// if d == 0: return                               // no duration, no move
    /// anim_start_pos  = float attribute 0x69
    /// anim_end_pos    = float attribute 0x66
    /// anim_start_time = now
    /// anim_end_time   = now + d
    /// animating; register for global message 3
    /// ```
    ///
    /// Nothing is drawn or announced here; the first frame tick moves the meter.
    pub fn start_animation(&mut self, ui: &mut UiSystem, me: ElemHandle) {
        if self.animating {
            return;
        }
        let duration = float_attr(ui, me, attr::SMOOTH_MOVEMENT_DURATION);
        if duration == 0.0 {
            return;
        }
        self.anim_start_pos = float_attr(ui, me, attr::POSITION);
        self.anim_end_pos = float_attr(ui, me, attr::GOAL_POSITION);
        self.anim_start_time = ui.now.0;
        self.anim_end_time = ui.now.0 + f64::from(duration);
        self.animating = true;
        ui.want_tick(me, true);
    }

    /// Behavior: one frame of a smooth move, on global message 3.
    ///
    /// ```text
    /// t = (now - anim_start_time) / (anim_end_time - anim_start_time)
    /// if t >= 1: t = 1; stop, and unregister from global message 3
    /// float attribute 0x69 = (anim_end_pos - anim_start_pos) * t + anim_start_pos
    /// ```
    ///
    /// A straight line from start to goal: the meter does not use the UI's easing table. The
    /// last step lands exactly on the goal, which is what raises `0x2E`.
    pub fn advance(&mut self, ui: &mut UiSystem, me: ElemHandle) {
        if !self.animating {
            return;
        }
        let t = (ui.now.0 - self.anim_start_time) / (self.anim_end_time - self.anim_start_time);
        #[allow(clippy::cast_possible_truncation)] // the client keeps the fraction as a float
        let t = if t >= 1.0 {
            self.animating = false;
            ui.want_tick(me, false);
            1.0_f32
        } else {
            t as f32
        };
        let (start, end) = (f64::from(self.anim_start_pos), f64::from(self.anim_end_pos));
        // The client works this out at full precision and rounds once, so `t == 1` gives the goal.
        #[allow(clippy::cast_possible_truncation)]
        let position = ((end - start) * f64::from(t) + start) as f32;
        self.write_position(ui, me, position);
    }

    /// Write the position, attribute `0x69`, from inside the meter.
    fn write_position(&mut self, ui: &mut UiSystem, me: ElemHandle, position: f32) {
        ui.set_attribute_float(me, attr::POSITION, position);
        // The write above cannot re-enter this element's own `on_set_attribute` -- its behavior
        // is lifted while it runs -- so the position's own arm is run here.
        self.position_set(ui, me, position);
    }

    /// Behavior: what a new position does beyond being drawn.
    ///
    /// ```text
    /// if |position - old_position| > 0.0002: old_position = position; broadcast 0x2D
    /// if |position - float attribute 0x66| <= 0.0002: broadcast 0x2E     // at the goal
    /// ```
    ///
    /// A meter nobody gives a goal has `0.0` for one, so it raises `0x2E` whenever it empties.
    fn position_set(&mut self, ui: &mut UiSystem, me: ElemHandle, position: f32) {
        self.position = position;
        if (position - self.old_position).abs() > EPSILON {
            self.old_position = position;
            ui.broadcast_element_message(me, msgid::METER_MOVED, 0, 0);
        }
        if (position - float_attr(ui, me, attr::GOAL_POSITION)).abs() <= EPSILON {
            ui.broadcast_element_message(me, msgid::METER_AT_GOAL, 0, 0);
        }
    }
}

impl Meter {
    /// The clip box the meter's child draw gives the child image.
    ///
    /// The client's own switch, with `w = box.width()` and `h = box.height()` (inclusive, so
    /// `x1 - x0 + 1`), `l` = float attribute `0x69`, and `trunc` truncating toward zero:
    ///
    /// | direction | what it writes |
    /// |---|---|
    /// | 1 | `x1 = x0 + trunc(w·l) - 1` |
    /// | 2 | `y1 = y0 + trunc(h·l) - 1` |
    /// | 3 | `x0 += trunc(w·(1-l))`, then `x1 = x0 + trunc(w·l) - 1` |
    /// | 4 | `y0 += trunc(h·(1-l))`, then `y1 = y0 + trunc(h·l) - 1` |
    /// | other | the box is left alone |
    ///
    /// and the result is then intersected with the clip the child already had — so
    /// a level above 1.0 cannot make the fill bigger than its own graphic. That matters: a
    /// server can hand out `cur > max` (a recorded session reaches mana 111 against a computed
    /// maximum of 100), and the client does not clamp `cur/max` either.
    ///
    /// Returns `None` — no narrowing — for a frame meter (which has no child image at all),
    /// for any child that is not id 2, and for a `move_fill` meter, whose child-update
    /// arm moves the child instead. `move_fill` remains unsupported; no shipped layout
    /// sets the attribute.
    #[must_use]
    pub fn child_clip(&self, child: crate::ElementId, box_: Box2D) -> Option<Box2D> {
        if self.frame_meter || self.move_fill || child != CHILD_IMAGE || !box_.is_valid() {
            return None;
        }
        #[allow(clippy::cast_precision_loss)]
        // the client's own operands are `long`s in an FMUL
        let (w, h) = (box_.width() as f32, box_.height() as f32);
        let l = self.position;
        let mut b = box_;
        match self.direction {
            direction::LEFT => b.x1 = b.x0 + dereth_primitives::num::to_i32(w * l) - 1,
            direction::TOP => b.y1 = b.y0 + dereth_primitives::num::to_i32(h * l) - 1,
            direction::RIGHT => {
                b.x0 += dereth_primitives::num::to_i32(w * (1.0 - l));
                b.x1 = b.x0 + dereth_primitives::num::to_i32(w * l) - 1;
            }
            direction::BOTTOM => {
                b.y0 += dereth_primitives::num::to_i32(h * (1.0 - l));
                b.y1 = b.y0 + dereth_primitives::num::to_i32(h * l) - 1;
            }
            _ => return None,
        }
        Some(b.intersect(&box_))
    }
}

impl Element for Meter {
    /// Only a smooth move registers for the frame tick, and it takes its time from the UI clock
    /// the host sets each frame.
    fn listen_to_global_message(&mut self, ctx: &mut ElemCtx<'_>, id: MessageId, _p: u32) {
        if id == crate::msg::global::TICK && self.animating {
            let me = ctx.me;
            self.advance(ctx.ui, me);
        }
    }

    /// The meter's attribute setter for the goal (`0x66`) and the position (`0x69`), plus the
    /// three members its initialization reads once.
    ///
    /// Initialisation reads bool attribute `0x67` and enum attribute `0x6F` **once**, and
    /// `UiSystem::initialize` step 4 replays every merged property through here, which is the
    /// same read at the same moment. A property that later *disappears* (`v == None`) is
    /// ignored for those three, because the client caches them and never looks again.
    fn on_set_attribute(&mut self, c: &mut ElemCtx<'_>, id: u32, v: Option<&crate::PropertyValue>) {
        let me = c.me;
        match (id, v) {
            (attr::GOAL_POSITION, Some(crate::PropertyValue::Float(f))) => {
                self.set_goal_position(c.ui, me, *f);
            }
            (attr::POSITION, Some(crate::PropertyValue::Float(f))) => {
                self.position_set(c.ui, me, *f);
            }
            (attr::FRAME_METER, Some(crate::PropertyValue::Bool(b))) => self.frame_meter = *b,
            (attr::MOVE_FILL, Some(crate::PropertyValue::Bool(b))) => self.move_fill = *b,
            (attr::CHILD_DIRECTION, Some(crate::PropertyValue::Enum(e))) => self.direction = *e,
            _ => {}
        }
    }

    fn child_clip(&self, child: crate::ElementId, child_screen: Box2D) -> Option<Box2D> {
        Self::child_clip(self, child, child_screen)
    }
}
