//! A thing's life as a line from the first month to the last: while the world has it, and where
//! something happened to it. A press goes to the month under the pointer.

use egui::{
    pos2, vec2, CornerRadius, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    WidgetType,
};
use lyceum_annals::timeline::Moment;
use lyceum_widgets::theme::{self, Look};
use lyceum_widgets::Mark;

use crate::panel::{Now, Wish};

/// How high the line with its marks is, and the years under it.
const HIGH: f32 = 14.0;
const YEARS: f32 = 14.0;
/// How near the pointer finds a mark.
const NEAR: f32 = 5.0;

/// What the line shows of a life.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span {
    /// While the world has it: from this month on, and until that one, when it goes.
    there: Vec<(usize, Option<usize>)>,
    /// Where something happened, and whether a person's change did it.
    marks: Vec<(usize, Mark, bool)>,
}

impl Span {
    /// The life `moments` tell; `yours` says of a month whether a person's change is in it.
    pub fn of(moments: &[Moment], yours: impl Fn(&Moment) -> bool) -> Self {
        let mut out = Self::default();
        for m in moments {
            let at = usize::from(m.layer);
            let mark = match m.there {
                (false, _) => {
                    out.there.push((at, None));
                    Mark::New
                }
                (true, false) => {
                    if let Some(last) = out.there.last_mut() {
                        last.1 = Some(at);
                    }
                    Mark::Gone
                }
                (true, true) => Mark::Changed,
            };
            out.marks.push((at, mark, yours(m)));
        }
        out
    }

    /// How many months changed it that neither brought it nor took it out.
    pub fn changed(&self) -> usize {
        let changed = self.marks.iter().filter(|m| m.1 == Mark::Changed);
        changed.count()
    }

    /// Draws it over the whole width of `ui`, with the years where `years`.
    pub fn show(&self, ui: &mut Ui, now: &Now<'_>, years: bool) {
        let look = Look::of(ui);
        let high = HIGH + if years { YEARS } else { 0.0 };
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::CLICK);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "History by month"));
        let months = &now.world.months;
        let last = months.len().saturating_sub(1).max(1);
        let line = Rect::from_min_size(rect.min, vec2(rect.width(), HIGH)).shrink2(vec2(4.0, 0.0));
        let y = line.center().y;
        #[allow(clippy::cast_precision_loss)] // a few hundred months
        let x = |at: usize| line.min.x + line.width() * at as f32 / last as f32;
        let painter = ui.painter();
        painter.hline(line.x_range(), y, Stroke::new(1.0, look.edge));
        for (from, to) in &self.there {
            let end = to.map_or(line.max.x, x);
            let run = Rect::from_min_max(pos2(x(*from), y - 1.5), pos2(end, y + 1.5));
            painter.rect_filled(run, CornerRadius::same(1), look.faint);
        }
        for (at, mark, yours) in &self.marks {
            let ink = look.tone(*mark).ink;
            let tick = Rect::from_center_size(pos2(x(*at), y), vec2(3.0, HIGH - 4.0));
            painter.rect_filled(tick, CornerRadius::same(1), ink);
            if *yours {
                // What a person did stands out of it.
                let dot = pos2(x(*at), rect.min.y + 1.5);
                painter.circle_filled(dot, 1.8, look.accent);
            }
        }
        let here = Rect::from_center_size(pos2(x(now.at), y), vec2(7.0, HIGH));
        let edge = Stroke::new(1.5, look.accent);
        painter.rect_stroke(here, CornerRadius::same(2), edge, StrokeKind::Inside);
        if years {
            let (mut said, mut free) = (0, f32::NEG_INFINITY);
            for (at, m) in months.iter().enumerate().filter(|(_, m)| m.year > 0) {
                if m.year == said || x(at) < free {
                    continue;
                }
                said = m.year;
                let (text, font) = (m.year.to_string(), theme::small());
                let text = painter.layout_no_wrap(text, font, look.weak);
                let to = Rect::from_min_size(pos2(x(at), line.max.y), text.size());
                if to.max.x <= rect.max.x {
                    painter.galley(to.min, text, look.weak);
                    free = to.max.x + 10.0;
                }
            }
        }
        let Some(p) = r.hover_pos() else { return };
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            clippy::cast_sign_loss
        )] // within the line
        let under =
            (((p.x - line.min.x) / line.width()).clamp(0.0, 1.0) * last as f32).round() as usize;
        // A month with something in it is wider than one without.
        let off = |at: usize| (x(at) - p.x).abs();
        let mut near = self.marks.iter().filter(|m| off(m.0) <= NEAR);
        let near = near.try_fold(None::<&(usize, Mark, bool)>, |best, m| {
            Some(Some(best.filter(|b| off(b.0) <= off(m.0)).unwrap_or(m)))
        });
        let (at, did) = match near.flatten() {
            Some((at, mark, _)) => (*at, Some(mark)),
            None => (under, None),
        };
        let words = match did {
            Some(mark) => format!("{}: {}", now.month(at), mark.words().to_lowercase()),
            None => now.month(at).to_owned(),
        };
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        if r.on_hover_text_at_pointer(words).clicked() {
            now.wish(Wish::Month(at));
        }
    }
}
