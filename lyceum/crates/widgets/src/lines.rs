//! A question of several lines: a line for each thing that is asked for, with offers for the part
//! of it that is typed, and every line that can't be read marked where it is.
//!
//! What is typed is taken with every letter; the program says which lines it can't read, and why
//! ([`Lines::wrong`]). That stands behind the line. Of the one a person is typing it is only said
//! in passing: it needn't be whole yet.
//!
//! | Keys | What they do |
//! |---|---|
//! | Enter | the chosen [`offer`](mod@crate::offer) takes its part's place; without one the next line begins |
//! | Ctrl+Enter | all of it is asked |
//! | Down, Up, Page Down, Page Up | through the offers while they are open |
//! | Down in the last line, Ctrl+Space in any | the offers open |
//! | Tab | the chosen offer takes its part's place; without one the keyboard goes on |
//! | Escape | the offers are closed; the keyboard leaves |

use std::ops::Range;
use std::sync::Arc;

use egui::text::CCursor;
use egui::{
    pos2, vec2, CornerRadius, Frame, Galley, Id, Key, Modifiers, Rect, RichText, ScrollArea, Sense,
    Shape, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
};

use crate::icon::Icon;
use crate::offer;
use crate::press;
use crate::question::{byte, Asks, Offering, Offers, QuestionAnswer, QuestionState};
use crate::text::{self, one_line};
use crate::theme::{self, Look, PAD};

/// How far in the text begins: the sign of a line that can't be read stands before it.
const IN: f32 = 24.0;
/// The room above the first line, and below the last.
const EDGE: f32 = 5.0;
/// The room between a line and why it can't be read, and the least room for that.
const BEHIND: f32 = 18.0;
const LEAST: f32 = 60.0;

/// Lines to ask for something in. Where they stand, and what was done with them, is told as for a
/// [question](crate::question::Question) of one line.
///
/// ```
/// # let ctx = egui::Context::default();
/// # lyceum_widgets::theme::put_on(&ctx);
/// use lyceum_widgets::lines::Lines;
/// use lyceum_widgets::question::QuestionState;
///
/// let (mut text, mut state) = ("Damage = 12\nWeigth = 3".to_owned(), QuestionState::default());
/// let wrong = [(1, "nothing is called Weigth")];
/// # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
/// let answer = Lines::new("rule").wrong(&wrong).show(ui, &mut text, &mut state);
/// if answer.asked {
///     println!("{text}");
/// }
/// # }).drop_without_applying_deltas();
/// ```
#[must_use = "lines are drawn by `show`"]
#[derive(Clone)]
pub struct Lines<'a> {
    id: Id,
    hint: &'a str,
    offers: Option<Offering<'a>>,
    of: u64,
    wrong: &'a [(usize, &'a str)],
    high: (usize, usize),
}

impl std::fmt::Debug for Lines<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lines")
            .field("hint", &self.hint)
            .field("wrong", &self.wrong)
            .finish_non_exhaustive()
    }
}

impl<'a> Lines<'a> {
    /// Lines told from others in the same place by `id`.
    pub fn new(id: impl egui::AsIdSalt) -> Self {
        Self {
            id: Id::new(id),
            hint: "",
            offers: None,
            of: 0,
            wrong: &[],
            high: (3, 9),
        }
    }

    /// What is read in them while they are empty: of several lines too.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// What a person may mean by the part they type: the whole text is given with the byte in it
    /// where they type. Asked again when one of the two is another, or what they are made
    /// [of](Self::of); and in an empty line only when the person asks for it.
    pub fn offers(mut self, offers: &'a dyn Fn(&str, usize) -> Offers<'a>) -> Self {
        self.offers = Some(offers);
        self
    }

    /// What the offers are made of, as a number that is another when that is.
    pub fn of(mut self, revision: u64) -> Self {
        self.of = revision;
        self
    }

    /// The lines that can't be read, counted from 0, and why.
    pub fn wrong(mut self, wrong: &'a [(usize, &'a str)]) -> Self {
        self.wrong = wrong;
        self
    }

    /// As high as so many lines at least, and at most: of more they scroll.
    pub fn high(mut self, least: usize, most: usize) -> Self {
        self.high = (least, most.max(least));
        self
    }

    /// How high they are with this text, as wide as there is room.
    #[must_use]
    pub fn height(&self, ui: &Ui, text: &str) -> f32 {
        let shown = if text.is_empty() { self.hint } else { text };
        let wide = (ui.available_width() - IN - PAD).max(20.0);
        let ink = egui::Color32::PLACEHOLDER;
        let laid = ui
            .painter()
            .layout(shown.to_owned(), theme::text(), ink, wide);
        let row = ui.fonts_mut(|f| f.row_height(&theme::text()));
        let (least, most) = self.high;
        #[allow(clippy::cast_precision_loss)] // a few lines
        let rows = laid.rows.len().clamp(least, most) as f32;
        (rows * row + 2.0 * EDGE).ceil()
    }

    /// Draws them as wide as there is room, and answers what was done with them. `text` changes
    /// with every letter.
    pub fn show(self, ui: &mut Ui, text: &mut String, state: &mut QuestionState) -> QuestionAnswer {
        let id = ui.make_persistent_id(self.id);
        let size = vec2(ui.available_width(), self.height(ui, text));
        let (_, rect) = ui.allocate_space(size);
        let had = ui.memory(|m| m.has_focus(id));
        if !state.offered.are_of(text) {
            // The program put another text there.
            state.rest(text);
        }

        // The keys that aren't the text's, before the field sees them.
        let (mut enter, mut tab, mut opens) = (false, false, false);
        let (mut asked, mut keys) = (false, Vec::new());
        if had {
            // Down leads on in the text, but from its last line.
            let last = !text[state.at.min(text.len())..].contains('\n');
            if self.offers.is_some() && (state.offered.are_open() || last) {
                keys = state.offered.hear(ui);
            }
            let takes = state.new_part(text).is_some();
            ui.input_mut(|i| {
                asked = i.consume_key(Modifiers::COMMAND, Key::Enter);
                opens = i.consume_key(Modifiers::CTRL, Key::Space);
                enter = takes && i.consume_key(Modifiers::NONE, Key::Enter);
                tab = takes && i.consume_key(Modifiers::NONE, Key::Tab);
            });
        }
        if opens && !state.offered.are_open() {
            keys.push(offer::Go::Down);
        }

        let field = self.field(ui, id, rect, text);
        if state.offered.are_open() && offer::are_pressed(ui.ctx()) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        let came = focused && !std::mem::replace(&mut state.here, focused);
        if came && !ui.input(|i| i.pointer.any_pressed()) {
            // Whoever comes with the keyboard goes on where the text ends.
            let end = text.chars().count();
            text::choose(ui.ctx(), id, end, end);
        }

        // What is offered for the part they type now, below its own line.
        let asks = self.offers.map(|offers| Asks {
            offers,
            of: self.of,
            first: false,
        });
        let mut clicked = false;
        match asks.filter(|_| focused) {
            Some(asks) => {
                let at = field.cursor_range.map(|c| c.primary);
                let row = at.map(|c| field.galley.pos_from_cursor(c));
                let row = row.map(|r| r.translate(field.galley_pos.to_vec2()));
                let row = row.unwrap_or(rect).y_range();
                let line = Rect::from_x_y_ranges(rect.x_range(), row).intersect(rect);
                let at = at.map_or(state.at, |c| byte(text, c.index.0));
                let rests = here(text, at).1.trim().is_empty();
                clicked = state.follow(ui, id, text, &field, line, asks, keys, rests);
            }
            None => state.rest(text),
        }
        let mut changed = false;
        if enter || tab || clicked {
            changed = asks.is_some_and(|asks| state.take(ui, id, text, asks));
            if !changed {
                state.offered.close();
            }
        }
        if asked {
            state.offered.close();
        }
        if focused {
            let takes = state.new_part(text).is_some();
            text::hold(ui, id, takes, state.offered.are_open());
        }
        press::keep(ui, id, Rect::NOTHING, had);
        let mut response = field.response.response;
        if changed {
            response.mark_changed();
        }
        QuestionAnswer { response, asked }
    }

    /// Draws the box in `rect` with the text in it, and what is wrong with its lines.
    fn field(
        &self,
        ui: &mut Ui,
        id: Id,
        rect: Rect,
        text: &mut String,
    ) -> egui::text_edit::TextEditOutput {
        let look = Look::of(ui);
        let focused = ui.memory(|m| m.has_focus(id));
        let edge = match (focused, self.wrong.is_empty()) {
            (true, _) => Stroke::new(1.5, look.accent),
            (false, true) => Stroke::new(1.0, look.edge),
            (false, false) => Stroke::new(1.0, look.ask.ink),
        };
        let round = CornerRadius::same(theme::ROUND);
        ui.painter()
            .rect(rect, round, look.paper, edge, StrokeKind::Inside);
        let room = rect.shrink2(vec2(2.0, EDGE));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(room));
        child.set_clip_rect(rect.shrink(1.5).intersect(ui.clip_rect()));
        let area = ScrollArea::vertical().id_salt("lines").auto_shrink(false);
        let shown = area.show(&mut child, |ui| {
            // What is behind the letters is known when they are laid.
            let behind = ui.painter().add(Shape::Noop);
            let size = vec2(ui.available_width(), room.height());
            let mut typed = std::mem::take(text);
            let field = text::field(ui, id, &mut typed, true, None, |f| {
                f.font(theme::text())
                    .text_color(look.text)
                    .hint_text(RichText::new(self.hint).color(look.faint))
                    .frame(Frame::new().inner_margin(egui::Margin {
                        left: 22,
                        right: 6,
                        ..egui::Margin::ZERO
                    }))
                    .min_size(size)
                    .desired_width(size.x)
            });
            *text = typed;
            let typing = field.cursor_range.filter(|_| focused);
            let typing = typing.map(|c| here(text, byte(text, c.primary.index.0)).0);
            let shapes = self.mark(ui, id, &field.galley, field.galley_pos, typing, text);
            ui.painter().set(behind, Shape::Vec(shapes));
            field
        });
        shown.inner
    }

    /// Marks the lines that can't be read, and says why behind each. Answers what belongs behind
    /// their letters.
    fn mark(
        &self,
        ui: &Ui,
        id: Id,
        galley: &Arc<Galley>,
        at: egui::Pos2,
        typing: Option<usize>,
        text: &str,
    ) -> Vec<Shape> {
        let look = Look::of(ui);
        let mut grounds = Vec::new();
        let wide = ui.max_rect();
        for (n, why) in self.wrong {
            let Some(line) = nth(text, *n) else { continue };
            let letters = |to: usize| text[..to].chars().count();
            let place = |to: usize| galley.pos_from_cursor(CCursor::new(letters(to)));
            let (first, last) = (place(line.start), place(line.end));
            let rows = Rect::from_min_max(
                pos2(wide.min.x, at.y + first.min.y),
                pos2(wide.max.x, at.y + last.max.y),
            );
            // It needn't be whole while it is typed.
            let (ink, sign) = if typing == Some(*n) {
                (look.weak, look.faint)
            } else {
                grounds.push(Shape::rect_filled(rows, 0.0, look.ask.wash));
                (look.ask.ink, look.ask.ink)
            };
            let middle = at.y + first.center().y;
            let left = pos2(wide.min.x + IN / 2.0 - 1.0, middle);
            Icon::Ask.paint(ui.painter(), left, 12.0, sign);
            let from = at.x + last.max.x + BEHIND;
            let room = (rows.max.x - PAD - from).max(0.0);
            let mut cut = true;
            if room >= LEAST {
                let words = one_line(ui.painter(), why, theme::small(), ink, room);
                cut = words.elided;
                let y = at.y + last.center().y - words.size().y / 2.0;
                ui.painter().galley(pos2(from, y), words, ink);
            }
            let told = ui.interact(rows, id.with(("wrong", n)), Sense::hover());
            let said = format!("Line {}: {why}", n + 1);
            told.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &said));
            if cut {
                told.on_hover_text(*why);
            }
        }
        grounds
    }
}

/// The line the byte `at` of `text` is in, counted from 0, and what stands in it.
fn here(text: &str, at: usize) -> (usize, &str) {
    let at = at.min(text.len());
    let n = text[..at].matches('\n').count();
    (n, nth(text, n).map_or("", |line| &text[line]))
}

/// The bytes of the line of `text` with this number, counted from 0.
fn nth(text: &str, n: usize) -> Option<Range<usize>> {
    let mut start = 0;
    let mut lines = text.split('\n').map(|line| {
        let from = start;
        start += line.len() + 1;
        from..from + line.len()
    });
    lines.nth(n)
}
