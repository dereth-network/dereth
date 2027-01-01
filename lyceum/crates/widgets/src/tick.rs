//! A box that is ticked or isn't, the same everywhere: in a form, in a menu, in a row of tools,
//! and before the entries of a list of which several are chosen.

use egui::containers::menu::is_in_menu;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, WidgetType,
};

use crate::icon::Icon;
use crate::menu;
use crate::theme::{self, Look};

/// How wide and how high the box is.
pub(crate) const SIDE: f32 = 15.0;
/// The room between it and its words.
pub(crate) const GAP: f32 = 8.0;

/// How a box stands there, beside whether it is ticked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
    /// Nobody is at it.
    Still,
    /// The pointer is over it.
    Over,
    /// It can't be changed.
    Locked,
}

/// Draws a box around `center`.
pub(crate) fn paint(painter: &Painter, look: &Look, center: Pos2, on: bool, how: How) {
    let at = Rect::from_center_size(center, Vec2::splat(SIDE));
    let (ground, edge) = match (on, how) {
        (true, How::Locked) => (look.weak, look.weak),
        (true, _) => (look.accent, look.accent),
        (false, How::Locked) => (look.panel, look.edge),
        (false, How::Over) => (look.hover, look.accent),
        (false, How::Still) => (look.paper, look.faint),
    };
    painter.rect(
        at,
        CornerRadius::same(3),
        ground,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    if on {
        Icon::Check.paint(painter, at.center(), 13.0, look.on_accent);
    }
}

/// Draws the ring around the box that has the keyboard.
pub(crate) fn ring(painter: &Painter, look: &Look, center: Pos2) {
    painter.rect_stroke(
        Rect::from_center_size(center, Vec2::splat(SIDE + 6.0)),
        CornerRadius::same(6),
        Stroke::new(1.5, look.accent),
        StrokeKind::Inside,
    );
}

/// A box with `words` beside it, that a press or the space bar ticks and clears. In a menu it is a
/// line like the others; elsewhere a sentence takes as many lines as it needs.
pub fn tick(ui: &mut Ui, on: &mut bool, words: &str) -> Response {
    let look = Look::of(ui);
    let pad = ui.spacing().button_padding.x;
    let room = if is_in_menu(ui) {
        f32::INFINITY
    } else {
        ui.available_width() - (pad + SIDE + GAP + pad)
    };
    let text = ui
        .painter()
        .layout(words.to_owned(), theme::text(), Color32::PLACEHOLDER, room);
    let line = ui.spacing().interact_size.y;
    let tall = match text.rows.len() {
        0 | 1 => line,
        _ => text.size().y + line - text.rows[0].height(),
    };
    let size = vec2(pad + SIDE + GAP + text.size().x + pad, tall);
    let (rect, mut response) = ui.allocate_at_least(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, words));
    if ui.is_rect_visible(rect) {
        let over = response.hovered();
        if (over || response.has_focus()) && is_in_menu(ui) {
            menu::on_a_box(ui.ctx());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(theme::ROUND), look.hover);
        }
        // Beside the first line.
        let center = pos2(rect.min.x + pad + SIDE / 2.0, rect.min.y + line / 2.0);
        let how = if over { How::Over } else { How::Still };
        paint(ui.painter(), look, center, *on, how);
        if response.has_focus() {
            ring(ui.painter(), look, center);
        }
        let room = Rect::from_min_max(pos2(center.x + SIDE / 2.0 + GAP, rect.min.y), rect.max);
        let at = Align2::LEFT_CENTER.align_size_within_rect(text.size(), room);
        ui.painter().galley(at.min, text, look.text);
    }
    response
}
