//! Short messages at the window's lower edge: what was done, and a way to undo it.
//!
//! A message goes by itself after a while, but not while the pointer rests on it. A warning stays
//! until it is closed.

use egui::accesskit::Role;
use egui::{
    pos2, vec2, Align2, Area, Context, CornerRadius, Id, Order, Rect, Sense, WidgetInfo, WidgetType,
};

use crate::icon::Icon;
use crate::press::second_press;
use crate::theme::{self, Look};

/// How long a message stays, in seconds.
const STAYS: f64 = 8.0;
/// How far above the lower edge: two lines there stay free, the window's own and a page's.
const LIFT: f32 = 2.0 * (theme::ROW + 4.0);
/// How many are shown at once: the oldest makes room.
const MOST: usize = 4;

/// The messages that are shown.
#[derive(Clone, Debug, Default)]
pub struct Toasts {
    list: Vec<Toast>,
    next: u64,
}

#[derive(Clone, Debug)]
struct Toast {
    id: u64,
    words: String,
    undo: bool,
    warning: bool,
    /// How much longer it stays, and since when.
    left: f64,
    since: Option<f64>,
}

impl Toasts {
    /// Says that something was done.
    pub fn say(&mut self, words: impl Into<String>) {
        self.add(words.into(), false, false);
    }

    /// Says that something was done that can be undone, and gives it a number:
    /// [`show`](Self::show) answers with it when the person wants that.
    pub fn undoable(&mut self, words: impl Into<String>) -> u64 {
        self.add(words.into(), true, false)
    }

    /// Says that something went wrong. It stays until the person closes it.
    pub fn warn(&mut self, words: impl Into<String>) {
        self.add(words.into(), false, true);
    }

    /// Takes a warning back that is no longer so.
    pub fn take_back(&mut self, words: &str) {
        self.list.retain(|t| !t.warning || t.words != words);
    }

    fn add(&mut self, words: String, undo: bool, warning: bool) -> u64 {
        let id = self.next;
        self.next += 1;
        // Said again, it is there once. What can be undone is a thing done each time.
        (self.list).retain(|t| undo || t.undo || t.warning != warning || t.words != words);
        self.list.push(Toast {
            id,
            words,
            undo,
            warning,
            left: STAYS,
            since: None,
        });
        if self.list.len() > MOST {
            // A warning only where there is nothing else, and never the new one.
            let mut older = self.list.iter().take(MOST);
            let oldest = older.position(|t| !t.warning).unwrap_or(0);
            self.list.remove(oldest);
        }
        id
    }

    /// Draws the messages over everything else. Answers the number of the one to undo.
    pub fn show(&mut self, ctx: &Context) -> Option<u64> {
        if self.list.is_empty() {
            return None;
        }
        let now = ctx.input(|i| i.time);
        // Another message may have come to where the first press was.
        let second = second_press(ctx);
        let mut undo = None;
        let mut closed = None;
        let shown = Area::new(Id::new("toasts"))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -LIFT))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for toast in &self.list {
                    let (undone, done) = toast.draw(ui);
                    if second {
                        continue;
                    }
                    if undone {
                        undo = Some(toast.id);
                    }
                    if undone || done {
                        closed = Some(toast.id);
                    }
                }
            });
        let rests = shown.response.contains_pointer();
        for t in &mut self.list {
            // The time the pointer rests on them doesn't count.
            let since = t.since.replace(now).unwrap_or(now);
            if !rests && !t.warning {
                t.left -= now - since;
            }
        }
        let before = self.list.len();
        self.list.retain(|t| t.left > 0.0 && closed != Some(t.id));
        if self.list.len() != before {
            ctx.request_repaint();
        }
        let next = self.list.iter().filter(|t| !t.warning).map(|t| t.left);
        if let Some(next) = next.min_by(f64::total_cmp).filter(|_| !rests) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(next + 0.01));
        }
        undo
    }
}

impl Toast {
    /// Draws one: whether its undo was pressed, and whether it was closed.
    fn draw(&self, ui: &mut egui::Ui) -> (bool, bool) {
        let look = Look::of(ui);
        let painter = ui.painter().clone();
        let ink = if self.warning {
            look.ask.ink
        } else {
            look.text
        };
        let lead = if self.warning { 18.0 } else { 0.0 };
        let words = painter.layout(self.words.clone(), theme::text(), ink, 420.0);
        let undo = self
            .undo
            .then(|| painter.layout_no_wrap("Undo".to_owned(), theme::bold(), look.accent));
        let undo_wide = undo.as_ref().map_or(0.0, |u| u.size().x + 24.0);
        let size = vec2(
            14.0 + lead + words.size().x + 10.0 + undo_wide + 30.0,
            words.size().y + 18.0,
        );
        let (rect, message) = ui.allocate_exact_size(size, Sense::hover());
        message.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &self.words));
        ui.ctx()
            .accesskit_node_builder(message.id, |node| node.set_role(Role::Alert));
        let shadow = ui.visuals().popup_shadow;
        let round = CornerRadius::same(theme::ROUND + 2);
        painter.add(shadow.as_shape(rect, round));
        let edge = if self.warning {
            look.ask.ink
        } else {
            look.edge
        };
        painter.rect(
            rect,
            round,
            look.panel,
            egui::Stroke::new(1.0, edge),
            egui::StrokeKind::Inside,
        );
        let mut x = rect.min.x + 14.0;
        if self.warning {
            let at = pos2(x + 4.0, rect.center().y);
            Icon::Ask.paint(&painter, at, 14.0, look.ask.ink);
            x += lead;
        }
        let wide = words.size().x;
        painter.galley(pos2(x, rect.min.y + 9.0), words, ink);
        x += wide + 10.0;

        let mut undone = false;
        if let Some(undo) = undo {
            let r = Rect::from_min_size(pos2(x, rect.min.y + 5.0), vec2(undo_wide, size.y - 10.0));
            let press = ui.interact(r, ui.id().with((self.id, "undo")), Sense::click());
            press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Undo"));
            if press.hovered() || press.has_focus() {
                painter.rect_filled(r, CornerRadius::same(theme::ROUND), look.select);
            }
            let at = Align2::CENTER_CENTER.align_size_within_rect(undo.size(), r);
            painter.galley(at.min, undo, look.accent);
            undone = press.clicked();
            press.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        let r = Rect::from_center_size(pos2(rect.max.x - 16.0, rect.center().y), vec2(20.0, 20.0));
        let press = ui.interact(r, ui.id().with((self.id, "close")), Sense::CLICK);
        press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Close message"));
        let ink = if press.hovered() {
            look.text
        } else {
            look.weak
        };
        Icon::Cross.paint(&painter, r.center(), 11.0, ink);
        (undone, press.clicked())
    }
}
