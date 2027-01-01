//! The strip of months: the whole of a world's time in one line, a month to a column.
//!
//! Every month has a bar for how much changed in it, and a special one has a flag. The one being
//! worked in stands out with its name above; the name of the one under the pointer is read there
//! too. Below the bars a tick says that the thing the person looks at is different from that month
//! on, and a square that they changed something in it.
//!
//! | Keys | What they do |
//! |---|---|
//! | Left, Right, the wheel | a month back, a month on |
//! | Page Up, Page Down | a year back, a year on |
//! | Ctrl+Left, Ctrl+Right | to the last or the next month with a tick |
//! | Home, End | the first month, the last |

use std::borrow::Cow;

use egui::emath::GuiRounding as _;
use egui::{
    pos2, vec2, Align2, CornerRadius, Event, EventFilter, Galley, Id, Key, MouseWheelUnit, Rect,
    Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
};
use std::sync::Arc;

use crate::parts::Parts;
use crate::press::{self, Press};
use crate::theme::{self, Look};

/// How high the strip is.
pub const HEIGHT: f32 = 68.0;
/// The room for the names above the bars.
const NAMES: f32 = 18.0;
/// The room for the ticks below them, and for the squares below those.
const TICKS: f32 = 5.0;
const SQUARES: f32 = 6.0;
/// The room for the years.
const YEARS: f32 = 14.0;

const SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A month of the world.
#[derive(Clone, Debug, Default)]
pub struct Month<'a> {
    /// Its year.
    pub year: u16,
    /// Its place in the year, from one.
    pub month: u8,
    /// How many things changed in it.
    pub changed: u32,
    /// What it is called, where that isn't its date.
    pub called: Option<Cow<'a, str>>,
    /// What makes it one of the special ones.
    pub special: Option<Cow<'a, str>>,
    /// The person changed something in it.
    pub yours: bool,
    /// The thing the person looks at is different from this month on.
    pub here: bool,
}

impl Month<'_> {
    /// Its name: `May 2003`, or what it is called instead.
    #[must_use]
    pub fn name(&self) -> String {
        if let Some(name) = &self.called {
            return name.to_string();
        }
        let short = usize::from(self.month)
            .checked_sub(1)
            .and_then(|m| SHORT.get(m))
            .unwrap_or(&"?");
        format!("{short} {}", self.year)
    }

    /// Its name and what there is to say about it.
    fn story(&self) -> String {
        let mut words = self.name();
        if let Some(special) = &self.special {
            words = format!("{words}, {special}");
        }
        match self.changed {
            0 => format!("{words}: no changes"),
            n => format!("{words}: {} changed", thousands(n)),
        }
    }
}

/// `1,250,000`.
fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Where a strip of months stands, kept by the program from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct MonthsState {
    /// The month being worked in, by its place in the strip.
    pub now: usize,
    waits: Option<Press>,
    /// What the wheel turned that wasn't a whole month.
    turned: f32,
}

impl MonthsState {
    /// Stands at this month, by its place in the strip.
    #[must_use]
    pub fn at(now: usize) -> Self {
        Self {
            now,
            ..Self::default()
        }
    }
}

/// What a person did with the strip this frame.
#[derive(Debug)]
pub struct MonthsAnswer {
    /// Of the whole strip.
    pub response: Response,
    /// The person went to another month: [`MonthsState::now`].
    pub moved: bool,
}

/// The strip of months.
#[must_use = "the strip is drawn by `show`"]
#[derive(Clone, Copy, Debug)]
pub struct Months<'a> {
    id: Id,
    months: &'a [Month<'a>],
}

impl<'a> Months<'a> {
    /// A strip of these months, in order.
    pub fn new(id: impl egui::AsIdSalt, months: &'a [Month<'a>]) -> Self {
        Self {
            id: Id::new(id),
            months,
        }
    }

    /// Draws the strip over the whole width there is.
    pub fn show(self, ui: &mut Ui, state: &mut MonthsState) -> MonthsAnswer {
        let id = ui.make_persistent_id(self.id);
        let had = ui.memory(|m| m.has_focus(id));
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), HEIGHT));
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let count = self.months.len();
        if count == 0 {
            return MonthsAnswer {
                response,
                moved: false,
            };
        }
        state.now = state.now.min(count - 1);
        let was = state.now;
        let strip = Strip {
            rect,
            count,
            ppp: ui.pixels_per_point(),
        };

        if let Some(p) = Press::next(
            ui,
            id,
            response.is_pointer_button_down_on(),
            &mut state.waits,
        )
        .filter(|p| !p.second)
        {
            state.now = strip.at(p.at.x);
        } else if response.dragged_by(egui::PointerButton::Primary) && state.waits.is_none() {
            if let Some(p) = response.interact_pointer_pos() {
                state.now = strip.at(p.x);
            }
        }
        if response.contains_pointer() {
            state.wheel(ui);
        }
        state.turn(ui, id, count - 1);
        if response.has_focus() {
            self.keys(ui, id, state);
        }
        let name = || self.months[state.now].name();
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(WidgetType::Slider, true, "Month");
            info.current_text_value = Some(name());
            info
        });
        self.paint(ui, id, &strip, state.now, &response);
        press::keep(ui, id, rect, had);
        MonthsAnswer {
            moved: state.now != was,
            response,
        }
    }

    fn keys(&self, ui: &Ui, id: Id, state: &mut MonthsState) {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter {
                    horizontal_arrows: true,
                    ..EventFilter::default()
                },
            );
        });
        let last = self.months.len() - 1;
        let ticks = |on: bool, from: usize| {
            if on {
                (from + 1..=last).find(|i| self.months[*i].here)
            } else {
                (0..from).rev().find(|i| self.months[*i].here)
            }
        };
        ui.input_mut(|i| {
            i.events.retain(|e| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } = e
                else {
                    return true;
                };
                if m.alt || m.shift {
                    return true;
                }
                let ctrl = m.command || m.ctrl;
                let now = state.now;
                state.now = match key {
                    Key::ArrowLeft if ctrl => ticks(false, now).unwrap_or(now),
                    Key::ArrowRight if ctrl => ticks(true, now).unwrap_or(now),
                    Key::ArrowLeft => now.saturating_sub(1),
                    Key::ArrowRight => (now + 1).min(last),
                    Key::PageUp => now.saturating_sub(12),
                    Key::PageDown => (now + 12).min(last),
                    Key::Home => 0,
                    Key::End => last,
                    _ => return true,
                };
                false
            });
        });
    }

    fn paint(&self, ui: &Ui, id: Id, strip: &Strip, now: usize, response: &Response) {
        let look = Look::of(ui);
        let painter = ui.painter_at(strip.rect);
        let px = 1.0 / strip.ppp;
        let bars = strip.bars();
        let ticks = bars.max.y + TICKS;
        let under = ticks + SQUARES;
        let over = response
            .hover_pos()
            .filter(|_| !response.is_pointer_button_down_on())
            .map(|p| strip.at(p.x));

        // The years: every other one on a ground of its own.
        let mut from = 0;
        while from < self.months.len() {
            let year = self.months[from].year;
            let to = self.months[from..]
                .iter()
                .position(|m| m.year != year)
                .map_or(self.months.len(), |n| from + n);
            let (a, b) = (strip.x(from), strip.x(to));
            if year.is_multiple_of(2) {
                painter.rect_filled(
                    Rect::from_min_max(pos2(a, bars.min.y), pos2(b, strip.rect.max.y)),
                    CornerRadius::ZERO,
                    look.header,
                );
            }
            let words = painter.layout_no_wrap(year.to_string(), theme::small(), look.weak);
            if words.size().x + 6.0 < b - a {
                let at = pos2(a + 4.0, under + (YEARS - words.size().y) / 2.0);
                painter.galley(at, words, look.weak);
            }
            from = to;
        }
        painter.rect_filled(
            Rect::from_min_max(
                pos2(bars.min.x, bars.max.y),
                pos2(bars.max.x, bars.max.y + px),
            ),
            CornerRadius::ZERO,
            look.edge,
        );

        // The months.
        let most = self.months.iter().map(|m| m.changed).max().unwrap_or(0);
        for (i, m) in self.months.iter().enumerate() {
            let (a, b) = (strip.x(i), strip.x(i + 1));
            let gap = if b - a > 4.0 { px.max(1.0) } else { 0.0 };
            if i == now {
                painter.rect_filled(
                    Rect::from_min_max(pos2(a, bars.min.y), pos2(b, under)),
                    CornerRadius::ZERO,
                    look.select,
                );
            } else if over == Some(i) {
                painter.rect_filled(
                    Rect::from_min_max(pos2(a, bars.min.y), pos2(b, under)),
                    CornerRadius::ZERO,
                    look.hover,
                );
            }
            if m.changed > 0 {
                // By the cube root: a quiet month beside a great one is still told from others.
                #[allow(clippy::cast_precision_loss, clippy::disallowed_methods)]
                // a height on the screen
                let share = (m.changed as f32 / most as f32).cbrt();
                let high = (share * (bars.height() - 2.0))
                    .max(1.5)
                    .round_to_pixels(strip.ppp);
                let color = if i == now {
                    look.accent
                } else if over == Some(i) {
                    look.weak
                } else {
                    look.faint
                };
                painter.rect_filled(
                    Rect::from_min_max(pos2(a, bars.max.y - high), pos2(b - gap, bars.max.y)),
                    CornerRadius::ZERO,
                    color,
                );
            }
            let middle = ((a + b - gap) / 2.0).round_to_pixels(strip.ppp);
            if m.here {
                painter.rect_filled(
                    Rect::from_min_max(pos2(middle - 1.0, bars.max.y), pos2(middle + 1.0, ticks)),
                    CornerRadius::ZERO,
                    look.accent,
                );
            }
            if m.yours {
                painter.rect_filled(
                    Rect::from_center_size(
                        pos2(middle, ticks + SQUARES / 2.0),
                        vec2(SQUARES - 1.0, SQUARES - 1.0),
                    ),
                    CornerRadius::same(1),
                    look.changed.ink,
                );
            }
            if m.special.is_some() {
                // A small flag on a pole, blowing the other way at the strip's end.
                let top = bars.min.y;
                let end = middle + 8.0;
                let tip = if end > strip.rect.max.x {
                    middle - 8.0
                } else {
                    end
                };
                painter.vline(middle, top..=bars.max.y, Stroke::new(1.0, look.text));
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        pos2(middle, top),
                        pos2(tip, top + 3.5),
                        pos2(middle, top + 7.0),
                    ],
                    look.text,
                    Stroke::NONE,
                ));
            }
        }
        if response.has_focus() {
            painter.rect_stroke(
                Rect::from_min_max(
                    pos2(strip.rect.min.x, bars.min.y),
                    pos2(strip.rect.max.x, strip.rect.max.y),
                ),
                CornerRadius::ZERO,
                Stroke::new(1.5, look.accent),
                StrokeKind::Inside,
            );
        }

        // The names above: of the month being worked in, and of the one under the pointer.
        let name = |i: usize, words: Arc<Galley>, ground, edge, ink| {
            let middle = (strip.x(i) + strip.x(i + 1)) / 2.0;
            let size = vec2(words.size().x + 14.0, NAMES - 2.0);
            let left = (middle - size.x / 2.0)
                .clamp(
                    strip.rect.min.x,
                    (strip.rect.max.x - size.x).max(strip.rect.min.x),
                )
                .round_to_pixels(strip.ppp);
            let r = Rect::from_min_size(pos2(left, strip.rect.min.y), size);
            painter.rect(
                r,
                CornerRadius::same(theme::ROUND),
                ground,
                Stroke::new(1.0, edge),
                StrokeKind::Inside,
            );
            let at = Align2::CENTER_CENTER.align_size_within_rect(words.size(), r);
            painter.galley(at.min, words, ink);
        };
        let words = |text: String, font, ink| painter.layout_no_wrap(text, font, ink);
        name(
            now,
            words(self.months[now].name(), theme::small_bold(), look.on_accent),
            look.accent,
            look.accent,
            look.on_accent,
        );
        if let Some(i) = over {
            name(
                i,
                words(self.months[i].story(), theme::small(), look.text),
                look.paper,
                look.faint,
                look.text,
            );
        }
        self.tell(ui, id, strip);
    }

    /// The months in the accessibility tree, each by its name.
    fn tell(&self, ui: &Ui, id: Id, strip: &Strip) {
        let mut parts = Parts::of(ui, id, |_| {});
        for (i, m) in self.months.iter().enumerate() {
            let across = strip.x(i)..=strip.x(i + 1);
            let place = Rect::from_x_y_ranges(across, strip.rect.y_range());
            parts.tell(id.with(i), place, |n| {
                n.set_role(egui::accesskit::Role::ListItem);
                n.set_label(m.name());
            });
        }
        parts.done();
    }
}

impl MonthsState {
    /// The wheel goes a month for every notch: down is on.
    fn wheel(&mut self, ui: &Ui) {
        ui.input_mut(|i| {
            for e in &i.events {
                let Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } = e
                else {
                    continue;
                };
                if modifiers.ctrl || modifiers.command {
                    continue;
                }
                let by = -(delta.x + delta.y);
                self.turned += match unit {
                    MouseWheelUnit::Line => by,
                    MouseWheelUnit::Page => by * 12.0,
                    MouseWheelUnit::Point => by / 40.0,
                };
            }
            i.smooth_scroll_delta = egui::Vec2::ZERO;
        });
    }

    /// Goes the whole months the wheel turned, once nothing is typed elsewhere any more.
    fn turn(&mut self, ui: &Ui, id: Id, last: usize) {
        let whole = self.turned.trunc();
        if whole == 0.0 || !press::others_are_done(ui, id) {
            return;
        }
        self.turned -= whole;
        let by = crate::table::whole(f64::from(whole.abs()));
        self.now = if whole > 0.0 {
            (self.now + by).min(last)
        } else {
            self.now.saturating_sub(by)
        };
    }
}

/// Where the months are.
struct Strip {
    rect: Rect,
    count: usize,
    ppp: f32,
}

impl Strip {
    fn bars(&self) -> Rect {
        Rect::from_min_max(
            pos2(self.rect.min.x, self.rect.min.y + NAMES),
            pos2(self.rect.max.x, self.rect.max.y - TICKS - SQUARES - YEARS),
        )
    }

    /// The left edge of a month, on a whole pixel.
    #[allow(clippy::cast_precision_loss)] // there are a few hundred months
    fn x(&self, month: usize) -> f32 {
        let share = month as f32 / self.count as f32;
        (self.rect.min.x + share * self.rect.width()).round_to_pixels(self.ppp)
    }

    /// The month at this place across, or the nearest.
    #[allow(clippy::cast_precision_loss)]
    fn at(&self, x: f32) -> usize {
        let share = (x - self.rect.min.x) / self.rect.width().max(1.0);
        let month = crate::table::whole(f64::from(share * self.count as f32));
        month.min(self.count - 1)
    }
}
