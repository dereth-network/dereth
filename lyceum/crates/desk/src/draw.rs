//! Small things every panel draws alike.

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, CursorIcon, FontId, Layout, Rect, Response, RichText,
    Sense, Ui, UiBuilder, WidgetInfo, WidgetType,
};
use lyceum_annals::tell::{many, number};
use lyceum_annals::timeline::Seen;
use lyceum_annals::{Phrase, Schema};
use lyceum_widgets::theme::{self, Look};
use lyceum_widgets::{Icon, Mark};

use crate::panel::{Now, Wish};

/// An area of its own in `rect` of `ui`, laid out from left to right in the middle of its height.
pub fn line(ui: &mut Ui, rect: Rect) -> Ui {
    let mut line = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    line.set_clip_rect(rect.expand(2.0).intersect(ui.clip_rect()));
    line
}

/// An area of its own in `rect` of `ui`.
pub fn area(ui: &mut Ui, rect: Rect) -> Ui {
    let mut area = ui.new_child(UiBuilder::new().max_rect(rect));
    area.set_clip_rect(rect.intersect(ui.clip_rect()));
    area
}

/// The first `height` of `rect`, and the rest.
pub fn cut(rect: Rect, height: f32) -> (Rect, Rect) {
    let at = (rect.min.y + height).min(rect.max.y);
    (
        Rect::from_min_max(rect.min, pos2(rect.max.x, at)),
        Rect::from_min_max(pos2(rect.min.x, at), rect.max),
    )
}

pub fn say(ui: &mut Ui, text: impl Into<String>, font: FontId, ink: Color32) -> Response {
    ui.add(egui::Label::new(RichText::new(text).font(font).color(ink)).selectable(false))
}

/// The title of a thing, cut off where the room ends. It has a menu for the pointer, but isn't one
/// more stop for the keys.
pub fn title(ui: &mut Ui, text: &str) -> Response {
    let text = RichText::new(text)
        .font(theme::title())
        .color(Look::of(ui).text);
    let title = egui::Label::new(text).truncate().selectable(false);
    ui.add(title.sense(egui::Sense::CLICK))
}

/// Text beside the point.
pub fn weak(ui: &mut Ui, text: impl Into<String>) -> Response {
    let ink = Look::of(ui).weak;
    say(ui, text, theme::text(), ink)
}

/// Shows that the keys are with what `r` is of, where they are.
pub fn keys_at(ui: &Ui, r: &Response) {
    if r.has_focus() {
        let edge = egui::Stroke::new(1.0, Look::of(ui).accent);
        let round = CornerRadius::same(theme::ROUND);
        let around = egui::StrokeKind::Outside;
        // What stands at the edge of its place has it around it all the same.
        let place = ui.clip_rect().expand(2.0);
        let painter = ui.painter().with_clip_rect(place);
        painter.rect_stroke(r.rect.expand(1.0), round, edge, around);
    }
}

/// A few words that lead somewhere when they are pressed.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    link_within(ui, text, f32::INFINITY)
}

/// A link cut off where `room` ends; all of it is shown while the pointer is on it then.
pub fn link_within(ui: &mut Ui, text: &str, room: f32) -> Response {
    let look = Look::of(ui);
    let mut job = LayoutJob::simple_singleline(text.to_owned(), theme::text(), look.accent);
    job.wrap = TextWrapping::truncate_at_width(room);
    let galley = ui.painter().layout_job(job);
    let is_cut = galley.elided;
    let (rect, mut r) = ui.allocate_exact_size(galley.size(), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Link, true, text));
    ui.painter().galley(rect.min, galley, look.accent);
    if r.hovered() {
        let y = rect.max.y - 1.0;
        let line = egui::Stroke::new(1.0, look.accent);
        ui.painter().hline(rect.x_range(), y, line);
    }
    keys_at(ui, &r);
    if is_cut {
        r = r.on_hover_text(text);
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// `words` one after the other, wrapped where `ui` wraps; those that lead to a page open it in the
/// person's browser.
pub fn phrases(ui: &mut Ui, now: &Now<'_>, words: &[Phrase], font: &FontId, ink: Color32) {
    let accent = Look::of(ui).accent;
    for w in words {
        let said = |ink| RichText::new(&w.text).font(font.clone()).color(ink);
        let Some(to) = &w.to else {
            ui.add(egui::Label::new(said(ink)).wrap());
            continue;
        };
        let r = ui.add(egui::Label::new(said(accent)).wrap().sense(Sense::click()));
        keys_at(ui, &r);
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        if r.on_hover_text(to).clicked() {
            now.wish(Wish::Browse(to.clone()));
        }
    }
}

/// The same for one that may be longer than its place, on as many lines as it takes: where it
/// leads is all to be seen.
pub fn long_link(ui: &mut Ui, text: &str) -> Response {
    let words = RichText::new(text)
        .font(theme::text())
        .color(Look::of(ui).accent);
    let r = ui.add(egui::Label::new(words).wrap().sense(Sense::click()));
    keys_at(ui, &r);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Link, true, text));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A button without a border that is only there when the pointer or the keyboard is.
pub fn quiet_button(ui: &mut Ui, text: &str, on: bool) -> Response {
    let look = Look::of(ui);
    let ink = if on { look.text } else { look.faint };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::text(), ink);
    let size = vec2(galley.size().x + 14.0, theme::ROW + 2.0);
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, on, text));
    if on && (r.hovered() || r.has_focus()) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme::ROUND), look.hover);
    }
    keys_at(ui, &r);
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, ink);
    r
}

/// The same with a shape before its words, in a color of its own.
pub fn icon_button(ui: &mut Ui, icon: Icon, text: &str, ink: Color32) -> Response {
    let look = Look::of(ui);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::text(), ink);
    let size = vec2(galley.size().x + 32.0, theme::ROW + 2.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
    if r.hovered() || r.has_focus() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme::ROUND), look.hover);
    }
    keys_at(ui, &r);
    let middle = rect.center().y;
    icon.paint(ui.painter(), pos2(rect.min.x + 14.0, middle), 12.0, ink);
    let at = pos2(rect.min.x + 25.0, middle - galley.size().y / 2.0);
    ui.painter().galley(at, galley, ink);
    r
}

/// The button of a page that does what the page is for.
pub fn main_button(ui: &mut Ui, text: &str, on: bool) -> Response {
    let look = Look::of(ui);
    let ink = if on { look.on_accent } else { look.faint };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::bold(), ink);
    let size = vec2(galley.size().x + 22.0, theme::ROW + 4.0);
    // One that waits for something keeps its place among the others: who goes on with Tab doesn't
    // come to the next one instead.
    let sense = if on {
        Sense::click()
    } else {
        Sense::focusable_noninteractive()
    };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, on, text));
    let ground = match (on, r.hovered()) {
        (true, false) => look.accent,
        (true, true) => look.accent.gamma_multiply(0.88),
        (false, _) => look.button,
    };
    let round = CornerRadius::same(theme::ROUND);
    ui.painter().rect_filled(rect, round, ground);
    if !on {
        let line = egui::Stroke::new(1.0, look.edge);
        let kind = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(rect, round, line, kind);
    }
    keys_at(ui, &r);
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, ink);
    r
}

/// `words` over the whole window, for as long as something is held over it.
pub fn over(ctx: &egui::Context, words: &str) {
    let look = Look::when(ctx.global_style().visuals.dark_mode);
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("held over"));
    let painter = ctx.layer_painter(layer);
    let all = ctx.content_rect();
    painter.rect_filled(all, CornerRadius::ZERO, look.page.gamma_multiply(0.86));
    let inner = all.shrink(14.0);
    let line = egui::Stroke::new(2.0, look.accent);
    painter.rect_stroke(
        inner,
        CornerRadius::same(theme::ROUND),
        line,
        egui::StrokeKind::Inside,
    );
    let at = egui::Align2::CENTER_CENTER;
    painter.text(all.center(), at, words, theme::title(), look.text);
}

/// The mark a thing seen so carries.
pub fn mark(seen: Seen) -> Option<Mark> {
    match seen {
        Seen::New => Some(Mark::New),
        Seen::Changed => Some(Mark::Changed),
        Seen::Removed => Some(Mark::Gone),
        Seen::Later(_) => Some(Mark::Later),
        Seen::Earlier(_) | Seen::Gone(_) | Seen::Never => None,
    }
}

/// The first letter of `text` as a sentence starts.
pub fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

/// One of several ways to look at something, with how many there are: chosen, it stands out.
pub fn choice(
    ui: &mut Ui,
    words: &str,
    n: impl Into<Option<usize>>,
    on: bool,
    mark: Option<Mark>,
) -> Response {
    let n = n.into().map(number);
    let look = Look::of(ui);
    let tone = mark.map(|m| look.tone(m));
    let ink = match (on, tone) {
        (_, Some(t)) => t.ink,
        (true, None) => look.accent,
        (false, None) => look.text,
    };
    let painter = ui.painter().clone();
    let font = if on { theme::bold() } else { theme::text() };
    let said = painter.layout_no_wrap(words.to_owned(), font, ink);
    let many = n.clone().unwrap_or_default();
    let many = painter.layout_no_wrap(many, theme::small(), look.weak);
    let size = vec2(said.size().x + many.size().x + 21.0, theme::ROW + 2.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo {
        current_text_value: n.clone(),
        ..WidgetInfo::selected(WidgetType::SelectableLabel, true, on, words)
    });
    let ground = match (on, r.hovered() || r.has_focus()) {
        (true, _) => Some(tone.map_or(look.select, |t| t.wash)),
        (false, true) => Some(look.hover),
        (false, false) => None,
    };
    let round = CornerRadius::same(theme::ROUND);
    if let Some(ground) = ground {
        painter.rect_filled(rect, round, ground);
    }
    keys_at(ui, &r);
    let left = rect.min.x + 8.0;
    let middle = rect.center().y;
    let after = left + said.size().x + 5.0;
    painter.galley(pos2(left, middle - said.size().y / 2.0), said, ink);
    painter.galley(pos2(after, middle - many.size().y / 2.0), many, look.weak);
    r
}

/// One of a few ways to look at something, of which one is always chosen.
pub fn way(ui: &mut Ui, words: &str, on: bool) -> Response {
    let look = Look::of(ui);
    let (font, ink) = if on {
        (theme::bold(), look.accent)
    } else {
        (theme::text(), look.text)
    };
    let said = ui.painter().layout_no_wrap(words.to_owned(), font, ink);
    let size = vec2(said.size().x + 16.0, theme::ROW + 2.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, words));
    let ground = match (on, r.hovered() || r.has_focus()) {
        (true, _) => Some(look.select),
        (false, true) => Some(look.hover),
        (false, false) => None,
    };
    if let Some(ground) = ground {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme::ROUND), ground);
    }
    keys_at(ui, &r);
    let at = rect.center() - said.size() / 2.0;
    ui.painter().galley(at, said, ink);
    r
}

/// What a person calls a thing of `kind`: `Cook book`.
pub fn kind_word(schema: &Schema, kind: u8) -> String {
    let word = schema.kinds.get(usize::from(kind)).map(|k| &k.word);
    word.map_or_else(String::new, |w| capital(w))
}

/// What a person calls many of them: `Cook books`.
pub fn kind_words(schema: &Schema, kind: u8) -> String {
    let one = kind_word(schema, kind);
    many(&one)
}
