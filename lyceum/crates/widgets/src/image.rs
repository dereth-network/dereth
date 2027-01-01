//! A picture that a list, a table or a form shows beside a text.
//!
//! It is a part of one of the program's textures: hundreds of small pictures on one of them are
//! drawn in one go, where a texture for each would be as many.

use egui::emath::GuiRounding as _;
use egui::{
    pos2, Color32, CornerRadius, CursorIcon, Id, Painter, Rect, Response, Sense, Stroke,
    StrokeKind, TextureId, Ui, Vec2, WidgetInfo, WidgetType,
};

use crate::theme::{self, Look};

/// A picture. The [default](Default) one is still to come: nothing is drawn where it will be, and
/// what stands beside it stays where it is when it is there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Image(Option<(TextureId, Rect)>);

impl Image {
    /// The `part` of a texture, whose corners are 0, 0 and 1, 1.
    #[must_use]
    pub const fn of(texture: TextureId, part: Rect) -> Self {
        Self(Some((texture, part)))
    }

    /// Whether it is there to be drawn.
    #[must_use]
    pub const fn is_there(&self) -> bool {
        self.0.is_some()
    }

    /// Draws it as a widget of its own, `side` high and wide.
    pub fn show(self, ui: &mut Ui, side: f32) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        self.paint(ui.painter(), rect);
        response
    }

    /// The same as a button that does what `words` say. Where the picture isn't there its edge is.
    pub fn button(self, ui: &mut Ui, side: f32, words: &str) -> Response {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        self.pressed(ui, rect, ui.id().with(words), words)
    }

    /// Draws that button in `rect`.
    pub(crate) fn pressed(self, ui: &Ui, rect: Rect, id: Id, words: &str) -> Response {
        let look = Look::of(ui);
        let round = CornerRadius::same(theme::ROUND);
        let press = ui.interact(rect.expand(2.0), id, Sense::CLICK);
        press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, words));
        if press.hovered() {
            let near = rect.expand(2.0);
            ui.painter().rect_filled(near, round, look.select);
        }
        if !self.is_there() {
            let edge = Stroke::new(1.0, look.edge);
            ui.painter()
                .rect_stroke(rect, round, edge, StrokeKind::Inside);
        }
        self.paint(ui.painter(), rect);
        press
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(words)
    }

    /// Draws it in `at`, on whole points of the screen.
    pub fn paint(self, painter: &Painter, at: Rect) {
        if let Some((texture, part)) = self.0 {
            let ppp = painter.pixels_per_point();
            painter.image(texture, at.round_to_pixels(ppp), part, Color32::WHITE);
        }
    }
}

/// All of a texture.
impl From<TextureId> for Image {
    fn from(texture: TextureId) -> Self {
        Self::of(texture, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)))
    }
}
