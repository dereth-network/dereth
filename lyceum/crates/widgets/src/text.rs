//! A line of text in the room it has: cut with an ellipsis where it is longer, and with the words
//! that were looked for standing out. And the field that every text is typed in.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use egui::text::{
    ByteIndex, CCursor, CCursorRange, LayoutJob, LayoutSection, TextFormat, TextWrapping,
};
use egui::text_edit::{TextEditOutput, TextEditState};
use egui::{
    pos2, vec2, Align, Color32, Context, CornerRadius, CursorIcon, Event, EventFilter, FontId,
    Frame, Galley, Id, Key, Margin, Painter, Rect, RichText, Sense, Stroke, StrokeKind, TextBuffer,
    TextEdit, Ui, UiBuilder, WidgetInfo, WidgetType,
};

use crate::icon::Icon;
use crate::theme::{self, Look, PAD, ROW};

/// `text` in one line, no wider than `width`.
pub fn one_line(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    one_line_with(painter, text, &[], font.clone(), font, color, color, width)
}

/// `text` in one line, no wider than `width`, with `spots` of it in another type and color.
#[allow(clippy::too_many_arguments)]
pub fn one_line_with(
    painter: &Painter,
    text: &str,
    spots: &[Range<usize>],
    font: FontId,
    spot_font: FontId,
    color: Color32,
    spot_color: Color32,
    width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob {
        break_on_newline: false,
        wrap: TextWrapping {
            // Room is measured in whole points, a text in parts of one: without the point more, a
            // text that just fits would lose its last letter.
            max_width: (width + 1.0).max(0.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        },
        ..LayoutJob::default()
    };
    let text = in_line(text);
    let mut add = |text: &str, format| add(&mut job, text, 0.0, format);
    let mut done = 0;
    for spot in spots {
        if done < spot.start {
            add(
                &text[done..spot.start],
                TextFormat::simple(font.clone(), color),
            );
        }
        add(
            &text[spot.clone()],
            TextFormat::simple(spot_font.clone(), spot_color),
        );
        done = spot.end;
    }
    if done < text.len() || text.is_empty() {
        add(&text[done..], TextFormat::simple(font, color));
    }
    painter.layout_job(job)
}

/// `text` with every line's end in the middle of it a space, one for each byte: places in it stay.
fn in_line(text: &str) -> Cow<'_, str> {
    if text.contains(['\n', '\r', '\t']) {
        Cow::Owned(text.replace(['\n', '\r', '\t'], " "))
    } else {
        Cow::Borrowed(text)
    }
}

/// Puts `text` behind what is in `job`, so far from it.
fn add(job: &mut LayoutJob, text: &str, space: f32, format: TextFormat) {
    // The typeface draws two ones together, and a column of numbers would be ragged by it:
    // letters in different sections keep their own width.
    let (mut rest, mut space) = (text, space);
    while !rest.is_empty() || job.sections.is_empty() {
        let end = rest.find("11").map_or(rest.len(), |at| at + 1);
        let start = job.text.len();
        job.text.push_str(&rest[..end]);
        job.sections.push(LayoutSection {
            leading_space: std::mem::take(&mut space),
            byte_range: ByteIndex(start)..ByteIndex(start + end),
            format: format.clone(),
        });
        rest = &rest[end..];
    }
}

/// A text among others in a line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run<'a> {
    pub text: &'a str,
    pub bold: bool,
    pub small: bool,
    pub color: Color32,
    /// How far it is from the one before.
    pub space: f32,
}

/// `runs` one behind the other: in one line no wider than `width`, or in as many as they need.
/// They are struck through where there is a color for that.
pub(crate) fn lay(
    painter: &Painter,
    runs: &[Run<'_>],
    struck: Option<Color32>,
    width: f32,
    one: bool,
) -> Arc<Galley> {
    let mut job = LayoutJob {
        break_on_newline: !one,
        wrap: TextWrapping {
            max_width: (width + 1.0).max(0.0),
            max_rows: if one { 1 } else { usize::MAX },
            break_anywhere: one,
            overflow_character: one.then_some('…'),
        },
        ..LayoutJob::default()
    };
    for run in runs.iter().filter(|r| !r.text.is_empty()) {
        let font = match (run.small, run.bold) {
            (false, false) => theme::text(),
            (false, true) => theme::bold(),
            (true, false) => theme::small(),
            (true, true) => theme::small_bold(),
        };
        let mut format = TextFormat::simple(font, run.color);
        if let Some(color) = struck {
            format.strikethrough = Stroke::new(1.0, color);
        }
        let first = job.sections.is_empty();
        let space = if first { 0.0 } else { run.space };
        let text = if one {
            in_line(run.text)
        } else {
            Cow::Borrowed(run.text)
        };
        add(&mut job, &text, space, format);
    }
    painter.layout_job(job)
}

/// Where the field is kept whose text was changed last.
const TYPED: &str = "typed";

/// The field `id` has a text nobody entered yet.
pub(crate) fn types(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(Id::new(TYPED), id));
}

/// What was typed in the field that has the keyboard is entered.
pub(crate) fn rests(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Id>(Id::new(TYPED)));
}

/// Whether the field that is typed in has a text nobody entered yet: one that was entered with its
/// key is no longer typed, though the field still has the keyboard.
#[must_use]
pub fn is_typed(ctx: &Context) -> bool {
    let last = ctx.data(|d| d.get_temp::<Id>(Id::new(TYPED)));
    ctx.text_edit_focused() && last.is_some() && last == ctx.memory(|m| m.focused())
}

/// Shows the field `id` that `text` is typed in, a `long` one of several lines, dressed as its
/// widget has it. It leaves the program the keys that are the program's. A text longer than its
/// line ends with an ellipsis while nobody types in it, where its type and color are `known`.
///
/// Egui's own cuts text with Ctrl+K and three keys more, which a Mac does with a key it has
/// besides; and it doesn't tell whether it had a use for the keys of undo.
pub(crate) fn field(
    ui: &mut Ui,
    id: Id,
    text: &mut dyn TextBuffer,
    long: bool,
    known: Option<(FontId, Color32)>,
    dress: impl for<'t> FnOnce(TextEdit<'t>) -> TextEdit<'t>,
) -> TextEditOutput {
    let mut kept = Vec::new();
    ui.input_mut(|i| {
        i.events.retain(|e| {
            let cuts = matches!(
                e,
                Event::Key { key: Key::H | Key::K | Key::U | Key::W, modifiers: m, .. } if m.command
            );
            if cuts {
                kept.push(e.clone());
            }
            !cuts
        });
    });
    let typed_in = ui.memory(|m| m.has_focus(id));
    let undoes = typed_in && ui.input(|i| i.events.iter().any(is_undo));
    let before = undoes.then(|| text.as_str().to_owned());

    let mut cut = known.filter(|_| !typed_in).map(|(font, color)| {
        move |ui: &Ui, text: &dyn TextBuffer, width: f32| {
            at_rest(ui, text.as_str(), &font, color, width)
        }
    });
    let mut field = if long {
        TextEdit::multiline(&mut *text).desired_rows(1)
    } else {
        let one = TextEdit::singleline(&mut *text);
        one.vertical_align(Align::Center).return_key(None)
    };
    if let Some(cut) = &mut cut {
        field = field.layouter(cut);
    }
    let shown = dress(field.id(id)).show(ui);
    if shown.response.response.changed() {
        types(ui.ctx(), id);
    } else if typed_in && !long && ui.input(|i| i.key_pressed(Key::Enter)) {
        rests(ui.ctx());
    }
    if !typed_in && shown.response.response.has_focus() {
        // From now on all of it can be gone through.
        ui.ctx().request_repaint();
    }

    ui.input_mut(|i| i.events.append(&mut kept));
    if let Some(before) = before {
        if text.as_str() == before {
            let pass = ui.ctx().cumulative_pass_nr();
            ui.data_mut(|d| d.insert_temp(Id::new(NOTHING_TO_UNDO), pass));
        } else {
            ui.input_mut(|i| i.events.retain(|e| !is_undo(e)));
        }
    }
    shown
}

/// The text of a field nobody types in, of which as much is shown as there is room for.
fn at_rest(ui: &Ui, text: &str, font: &FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font.clone(), color);
    // All else is as in the field that is typed in, or the text would jump.
    job.keep_trailing_whitespace = true;
    let between = ui.spacing().extra_text_line_spacing;
    ui.fonts_mut(|f| {
        let high = f.row_height(font) + between;
        for section in &mut job.sections {
            section.format.line_height = Some(high);
        }
        let whole = f.layout_job(job.clone());
        if whole.size().x <= width + 1.0 {
            return whole;
        }
        job.wrap = TextWrapping::truncate_at_width(width);
        f.layout_job(job)
    })
}

/// How high the box is that something is looked for in.
pub(crate) const FIND: f32 = ROW + 4.0;

/// Shows that box in `rect`: a glass or another `icon`, the text that is typed, and a cross that
/// empties it. Its widget [holds](hold) the keys it has a use for.
pub(crate) fn find_box(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    typed: &mut String,
    hint: &str,
    icon: Icon,
) -> TextEditOutput {
    let look = Look::of(ui);
    let focused = ui.memory(|m| m.has_focus(id));
    let painter = ui.painter().clone();
    painter.rect(
        rect,
        CornerRadius::same(theme::ROUND),
        look.paper,
        Stroke::new(1.0, if focused { look.accent } else { look.edge }),
        StrokeKind::Inside,
    );
    let middle = rect.center().y;
    icon.paint(
        &painter,
        pos2(rect.min.x + PAD + 6.0, middle),
        13.0,
        look.weak,
    );
    let clear = (!typed.is_empty()).then(|| {
        let at = pos2(rect.max.x - PAD - 5.0, middle);
        Rect::from_center_size(at, vec2(18.0, rect.height() - 4.0))
    });
    let room = Rect::from_min_max(
        rect.min,
        pos2(clear.map_or(rect.max.x - PAD, |c| c.min.x), rect.max.y),
    );
    let mut child = ui.new_child(UiBuilder::new().id_salt("finder").max_rect(room));
    let known = Some((theme::text(), look.text));
    let mut shown = field(&mut child, id, typed, false, known, |f| {
        f.font(theme::text())
            .text_color(look.text)
            .hint_text(RichText::new(hint).color(look.faint))
            .frame(Frame::new().inner_margin(Margin {
                left: 23,
                ..Margin::ZERO
            }))
            .min_size(room.size())
            .desired_width(room.width())
    });
    if let Some(clear) = clear {
        let press = ui.interact(clear, id.with("clear"), Sense::CLICK);
        let ink = if press.hovered() {
            look.text
        } else {
            look.weak
        };
        Icon::Cross.paint(&painter, clear.center(), 11.0, ink);
        press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Clear"));
        if press.clicked() {
            typed.clear();
            shown.response.response.mark_changed();
            ui.memory_mut(|m| m.request_focus(id));
        }
        press.on_hover_cursor(CursorIcon::Default);
    }
    shown
}

/// These keys are the field's from here on: the arrows, and Tab and Escape if it has a use for
/// them. The others lead away from it.
pub(crate) fn hold(ui: &Ui, id: Id, tab: bool, escape: bool) {
    let keys = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        tab,
        escape,
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, keys));
}

/// Chooses what is between two places of the text in the field `id`, told by the letters before
/// them. The person goes on from the second, which stays in view.
pub(crate) fn choose(ctx: &Context, id: Id, from: usize, to: usize) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let range = CCursorRange::two(CCursor::new(from), CCursor::new(to));
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

/// Where a field leaves word that it had no use for the keys of undo.
const NOTHING_TO_UNDO: &str = "nothing that was typed can be undone";

/// The keys of undo were pressed in this frame, and the text that has the keyboard had no use for
/// them: they are the program's.
pub(crate) fn nothing_to_undo(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(Id::new(NOTHING_TO_UNDO))) == Some(ctx.cumulative_pass_nr())
}

/// The keys of undo and of its opposite.
fn is_undo(event: &Event) -> bool {
    matches!(
        event,
        Event::Key { key: Key::Z | Key::Y, pressed: true, modifiers: m, .. } if m.command && !m.alt
    )
}
