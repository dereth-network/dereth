//! Scrolling through a very long view.
//!
//! The place is a double: four hundred thousand rows are nine million points, where a single
//! would step by whole points and the last rows would tremble.

use egui::{pos2, CornerRadius, CursorIcon, Id, Rangef, Rect, Sense, Ui};

use crate::theme::Look;

/// How wide a scroll bar is.
pub(crate) const BAR: f32 = 12.0;
/// How short its handle gets.
const SHORTEST: f32 = 30.0;

/// Where a view stands along one side: how much of the content is before it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place(pub f64);

impl Place {
    /// Moved as little as shows `from..to` in a view of `room`.
    pub fn show(&mut self, from: f64, to: f64, room: f64) {
        if to - self.0 > room {
            self.0 = to - room;
        }
        if from < self.0 {
            self.0 = from;
        }
    }

    /// Kept within the content.
    pub fn keep(&mut self, content: f64, room: f64) {
        self.0 = self.0.clamp(0.0, (content - room).max(0.0));
    }

    /// Moved along while something is drawn past the edge of the `view`, the faster the farther
    /// `at` is from it. Says whether there was somewhere to go.
    pub fn draw(&mut self, ui: &Ui, at: f32, view: Rangef, content: f64) -> bool {
        let past = (at - view.max).max(0.0) - (view.min - at).max(0.0);
        let was = self.0;
        self.0 += f64::from(past * ui.input(|i| i.stable_dt).min(0.1) * 12.0);
        self.keep(content, f64::from(view.span()));
        self.0 != was
    }
}

/// A scroll bar in `rect`, upright or lying: draws it, and moves `place` as it is dragged.
pub(crate) fn bar(ui: &Ui, id: Id, rect: Rect, upright: bool, place: &mut Place, content: f64) {
    let room = f64::from(if upright { rect.height() } else { rect.width() });
    if content <= room || room <= 0.0 {
        return;
    }
    let look = Look::of(ui);
    // No stop for Tab: what it moves has keys of its own.
    let response = ui.interact(rect, id, Sense::CLICK | Sense::DRAG);
    let (from, along) = if upright {
        (rect.min.y, response.interact_pointer_pos().map(|p| p.y))
    } else {
        (rect.min.x, response.interact_pointer_pos().map(|p| p.x))
    };
    let length = (room * room / content).max(f64::from(SHORTEST)).min(room);
    let free = (room - length).max(1.0);
    let start = |place: &Place| place.0 / (content - room) * free;
    if let Some(p) = along.filter(|_| response.is_pointer_button_down_on()) {
        let p = f64::from(p - from);
        let grip = Id::new((id, "grip"));
        if ui.input(|i| i.pointer.any_pressed()) {
            // Beside the handle, the handle comes to the pointer.
            let at = start(place);
            let held = if (at..at + length).contains(&p) {
                p - at
            } else {
                length / 2.0
            };
            ui.data_mut(|d| d.insert_temp(grip, held));
        }
        let held = ui.data(|d| d.get_temp::<f64>(grip)).unwrap_or(length / 2.0);
        place.0 = (p - held) / free * (content - room);
        place.keep(content, room);
    }
    let near = |v: f64| {
        #[allow(clippy::cast_possible_truncation)] // a place on the screen
        let v = v as f32;
        from + v
    };
    let at = start(place);
    let (a, b) = (near(at), near(at + length));
    let handle = if upright {
        Rect::from_min_max(pos2(rect.min.x + 3.0, a), pos2(rect.max.x - 2.0, b))
    } else {
        Rect::from_min_max(pos2(a, rect.min.y + 3.0), pos2(b, rect.max.y - 2.0))
    };
    let color = if response.is_pointer_button_down_on() {
        look.weak
    } else if response.hovered() {
        look.faint
    } else {
        look.edge
    };
    ui.painter()
        .rect_filled(handle.shrink(0.5), CornerRadius::same(3), color);
    response.on_hover_cursor(CursorIcon::Default);
}

/// What the wheel moved over `rect` this frame, taken so that nothing around it moves too.
pub(crate) fn wheel(ui: &Ui, rect: Rect) -> egui::Vec2 {
    if !ui.rect_contains_pointer(rect) {
        return egui::Vec2::ZERO;
    }
    ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta))
}
