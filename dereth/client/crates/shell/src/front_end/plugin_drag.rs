//! Game objects dragged between the interface shown and the plugins' windows of their own drawing.
//! Each frame the host is told what the player carries on the pointer once the interface shown has
//! handled the frame's input, and an object a plugin puts there is picked up as the player's own
//! pick-up would, while the button is held on the plugin's window; the interface shown carries it
//! from then on. Let go over a plugin's window, what the pointer carries is that plugin's and the
//! interface drops it nowhere; anywhere else the interface's own drop takes it.

use dereth_plugin_host::PluginHost;
use dereth_primitives::ObjectId;

use super::{ClientShell, Cx};
use crate::platform::host::Host;

/// What the shell keeps of the drags from one frame to the next.
#[derive(Debug, Default)]
pub(crate) struct Drags {
    /// What the interface shown carried when the host was last told.
    carried: Option<ObjectId>,
    /// Whether the left button is down.
    pub(super) left_down: bool,
    /// Where the pointer is, in the screen's pixels.
    pub(super) pointer: (f32, f32),
}

/// The game object the modern interface's drag carries: an item picked up from a pack or the
/// paper doll, not a shortcut, a vendor's or a salvage row.
fn modern_carried(ui: &dereth_ui::UiSystem) -> Option<ObjectId> {
    let drag = ui.drag_state();
    drag.element?;
    let info = dereth_ui_screens::items::widget::inq_drop_icon_info(ui, drag.owner?);
    info.item.filter(|_| info.is_inventory_move())
}

impl<H: Host> ClientShell<H> {
    /// The game object the interface shown carries on the pointer.
    pub(super) fn carried(&self) -> Option<ObjectId> {
        if self.horizon.active {
            self.horizon.active().and_then(|ui| ui.carried())
        } else if self.classic.active {
            self.classic.active().and_then(|ui| ui.carried())
        } else {
            self.modern.ui.as_ref().and_then(|s| modern_carried(&s.ui))
        }
    }

    /// Put `object` on the pointer under the interface shown, as the player's own pick-up of it:
    /// whether it was taken up. Only one of the player's own, while the button is held.
    fn carry(&mut self, cx: &Cx<'_, H>, object: ObjectId) -> bool {
        if !self.plugins.drag.left_down || !cx.model().is_owned_by_player(object) {
            return false;
        }
        if let Some(ui) = self.horizon.active_mut() {
            ui.carry(object);
            return true;
        }
        if let Some(ui) = self.classic.active_mut() {
            ui.carry(object);
            return true;
        }
        let Some(shell) = self.modern.ui.as_mut() else {
            return false;
        };
        let Some(screen) = crate::hud_drive::game_screen(&mut shell.flow) else {
            return false;
        };
        use dereth_ui_screens::screens::gameplay_host::GameCall;
        let call = GameCall::PickUp {
            item: object,
            taken: false,
        };
        matches!(
            crate::hud_drive::game_call(&mut shell.ui, screen, call),
            GameCall::PickUp { taken: true, .. }
        )
    }

    /// What the pointer carries was taken by a plugin's window as the button was let go: the
    /// interface shown drops it nowhere.
    fn carried_taken(&mut self) {
        if let Some(ui) = self.horizon.active_mut() {
            ui.carried_taken();
        } else if let Some(ui) = self.classic.active_mut() {
            ui.carried_taken();
        } else if let Some(shell) = self.modern.ui.as_mut() {
            shell.ui.cancel_drag_and_drop();
        }
    }

    /// Each frame, before the interface shown handles the frame's input: what was carried and is
    /// no longer was given up, and what plugins put on the pointer is picked up.
    pub(super) fn follow_drags(&mut self, cx: &mut Cx<'_, H>) {
        let mut now = self.carried();
        let was = std::mem::replace(&mut self.plugins.drag.carried, now);
        let asked = match super::plugins::host_mut(cx) {
            Some(host) => {
                if let Some(was) = was.filter(|w| Some(*w) != now) {
                    host.drag_ended(was.0, false);
                }
                host.take_drag_requests()
            }
            None => return,
        };
        let mut refused = Vec::new();
        for (_, object) in asked {
            let object = ObjectId(object);
            if now.is_none() && self.carry(cx, object) {
                now = Some(object);
            } else {
                refused.push(object);
            }
        }
        self.plugins.drag.carried = now;
        if let Some(host) = super::plugins::host_mut(cx) {
            for object in refused {
                host.drag_ended(object.0, false);
            }
        }
    }

    /// Each frame, once the interface shown has handled the frame's input: the host is told what
    /// the pointer carries now, so the plugins hear of a pick-up with the next frame's facts under
    /// every interface.
    pub(super) fn report_drag(&mut self, cx: &mut Cx<'_, H>) {
        let now = self.carried();
        if let Some(host) = super::plugins::host_mut(cx) {
            host.set_dragging(now.map(|o| o.0));
        }
    }

    /// The left button was let go, before the interface shown sees it: the plugins' windows hear
    /// it, and what the pointer carries is dropped there, over a plugin's window, or left to the
    /// interface's own drop. Whether the plugins keep the release from the game.
    pub(super) fn drag_released(&mut self, host: &mut PluginHost) -> bool {
        let held = host.immediate_button(dereth_plugin_immediate::Button::Left, false);
        let Some(object) = self.carried() else {
            return held;
        };
        let (x, y) = self.plugins.drag.pointer;
        if host.drop_object(object.0, x, y) {
            self.carried_taken();
        } else {
            host.drag_ended(object.0, true);
            // The press was on a plugin's window, so the modern interface's own input never saw
            // the button go down and will not see it come up: its drag is let go here.
            if held && !self.horizon.active && !self.classic.active {
                if let Some(shell) = self.modern.ui.as_mut() {
                    #[allow(clippy::cast_possible_truncation)] // screen pixels
                    shell.ui.mouse_up(
                        dereth_ui::focus::action::PRIMARY_CLICK,
                        x as i32,
                        y as i32,
                        false,
                    );
                }
            }
        }
        // The interface sees the release whatever took the drop, so nothing stays held.
        false
    }
}
