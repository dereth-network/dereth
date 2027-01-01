//! What there is to say of a value beside what is typed: a line of small words under it in a form,
//! with something to press behind them.

use egui::{pos2, vec2, CursorIcon, Rect, Sense, Stroke, Ui, WidgetInfo, WidgetType};

use crate::field::{FormState, IN, UNDER};
use crate::one_line;
use crate::theme::{self, Look};

/// How far what is pressed is from the words before it.
const APART: f32 = 10.0;

/// Says `words` under the value of the line that was drawn last in `form`, and behind them what can
/// be pressed: `press`, which is always whole, however long the words are. Whether it was pressed.
pub fn aside(ui: &mut Ui, form: &FormState, words: &str, press: &str) -> bool {
    let look = Look::of(ui);
    let (id, room) = ui.allocate_space(vec2(ui.available_width().max(0.0), UNDER));
    let painter = ui.painter();
    let link = painter.layout_no_wrap(press.to_owned(), theme::small(), look.accent);
    let left = room.min.x + form.sides(room.width()).0 + IN;
    let wide = room.max.x - left - link.size().x - APART;
    let said = one_line(painter, words, theme::small(), look.weak, wide.max(0.0));
    let middle = |size: egui::Vec2| room.center().y - size.y / 2.0;
    let place = Rect::from_min_size(pos2(left, middle(said.size())), said.size());
    let (cut, right) = (said.elided, place.max.x);
    let next = if words.is_empty() {
        left
    } else {
        right + APART
    };
    painter.galley(place.min, said, look.weak);
    let at = Rect::from_min_size(pos2(next, middle(link.size())), link.size());
    painter.galley(at.min, link, look.accent);

    if !words.is_empty() {
        let told = ui.interact(place, id.with("words"), Sense::hover());
        told.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, words));
        if cut {
            told.on_hover_text(words);
        }
    }
    let r = ui.interact(
        at.expand(3.0).intersect(room),
        id.with("press"),
        Sense::CLICK,
    );
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, press));
    if r.hovered() {
        let under = Stroke::new(1.0, look.accent);
        ui.painter().hline(at.x_range(), at.max.y - 0.5, under);
    }
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
