//! A chip: a few words on a ground of their own, that say what a value or a row is.

use egui::emath::GuiRounding as _;
use egui::{pos2, vec2, Align2, CornerRadius, Painter, Rect, Response, Sense, Stroke, Ui, Widget};

use crate::icon::Icon;
use crate::theme::{self, Look, Mark, Tone};

/// How high a chip is.
pub const HEIGHT: f32 = 17.0;
/// The room between its edge and its words.
const PAD: f32 = 6.0;
/// The size of its shape, and the room it takes.
const SHAPE: f32 = 9.0;

/// A few words that say what a value or a row is.
///
/// One of a [`Mark`] carries the mark's color and its shape; one without is plain, for what is in
/// the ordinary way of things (*From May 2003*).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chip<'a> {
    words: std::borrow::Cow<'a, str>,
    mark: Option<Mark>,
    /// The shape before its words, where that isn't the mark's own.
    icon: Option<Icon>,
    quiet: bool,
}

impl<'a> Chip<'a> {
    /// A plain chip.
    pub fn new(words: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        Self {
            words: words.into(),
            mark: None,
            icon: None,
            quiet: false,
        }
    }

    /// A mark in its own words.
    #[must_use]
    pub fn of(mark: Mark) -> Self {
        Self::new(mark.words()).mark(mark)
    }

    /// A mark in a word or two, for the narrow room beside a value.
    #[must_use]
    pub fn brief(mark: Mark) -> Self {
        Self::new(mark.brief()).mark(mark)
    }

    /// With a mark's color and shape, and the words it has.
    #[must_use]
    pub fn mark(mut self, mark: Mark) -> Self {
        self.mark = Some(mark);
        self
    }

    /// With this shape in the place of its mark's: for words that mean something else in the same
    /// color.
    #[must_use]
    pub fn shape(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Without a mark it is only its words: where a dozen of them stand below each other, the one
    /// with a mark is the one to see.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// The same, with words of its own.
    pub(crate) fn kept(self) -> Chip<'static> {
        Chip {
            words: self.words.into_owned().into(),
            mark: self.mark,
            icon: self.icon,
            quiet: self.quiet,
        }
    }

    /// Its words.
    #[must_use]
    pub fn words(&self) -> &str {
        &self.words
    }

    /// How wide it is drawn.
    #[must_use]
    pub fn width(&self, painter: &Painter) -> f32 {
        let words = painter.layout_no_wrap(
            self.words.to_string(),
            theme::small(),
            egui::Color32::PLACEHOLDER,
        );
        let shape = if self.mark.is_some() {
            SHAPE + 3.0
        } else {
            0.0
        };
        (words.size().x + shape + 2.0 * PAD).ceil()
    }

    /// How far in what can be seen of it begins: one that is only its words has room before them.
    pub(crate) fn margin(&self) -> f32 {
        if self.quiet && self.mark.is_none() {
            PAD
        } else {
            0.0
        }
    }

    /// Draws it with its left edge in the middle of `rect`'s, no wider than `rect`; the room it
    /// took.
    pub fn paint(&self, painter: &Painter, look: &Look, rect: Rect, over: bool) -> Rect {
        let ppp = painter.pixels_per_point();
        let tone = self.mark.map_or(
            Tone {
                ink: look.weak,
                wash: look.header,
            },
            |m| look.tone(m),
        );
        let width = self.width(painter).min(rect.width());
        let min = pos2(rect.min.x, rect.center().y - HEIGHT / 2.0).round_to_pixels(ppp);
        let ground = Rect::from_min_size(min, vec2(width, HEIGHT));
        // A plain chip has an edge: its ground is a pane's own.
        let edge = if over {
            Stroke::new(1.0, tone.ink)
        } else if self.mark.is_none() {
            Stroke::new(1.0, look.edge)
        } else {
            Stroke::NONE
        };
        if over || self.mark.is_some() || !self.quiet {
            painter.rect(
                ground,
                CornerRadius::same(theme::ROUND),
                tone.wash,
                edge,
                egui::StrokeKind::Inside,
            );
        }
        let mut x = ground.min.x + PAD;
        if let Some(mark) = self.mark {
            self.icon.unwrap_or(Icon::of(mark)).paint(
                painter,
                pos2(x + SHAPE / 2.0, ground.center().y),
                SHAPE,
                tone.ink,
            );
            x += SHAPE + 3.0;
        }
        let words = crate::text::one_line(
            painter,
            &self.words,
            theme::small(),
            tone.ink,
            ground.max.x - PAD + 1.0 - x,
        );
        let at = Align2::LEFT_CENTER.align_size_within_rect(
            words.size(),
            Rect::from_min_max(pos2(x, ground.min.y), ground.max),
        );
        painter.galley(at.min, words, tone.ink);
        ground
    }
}

impl Widget for Chip<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let look = Look::of(ui);
        let size = vec2(self.width(ui.painter()), HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        if ui.is_rect_visible(rect) {
            self.paint(ui.painter(), look, rect, false);
        }
        let kind = egui::WidgetType::Label;
        response.widget_info(|| egui::WidgetInfo::labeled(kind, ui.is_enabled(), &*self.words));
        response
    }
}
