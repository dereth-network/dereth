//! Panes side by side or one over the other, with their borders to draw.
//!
//! One [`Panes`] serves a whole window: it keeps the size of every pane a person drew and which
//! ones they closed, by the panes' names, and is worth keeping between starts.
//!
//! ```
//! # let ctx = egui::Context::default();
//! use lyceum_widgets::split::{Panes, Split};
//!
//! let mut panes = Panes::default();
//! # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
//! Split::across()
//!     .pane("things", 260.0)
//!     .rest("table")
//!     .pane("form", 420.0)
//!     .show(ui, &mut panes, |ui, name| match name {
//!         "things" => { ui.label("a list"); }
//!         "table" => { ui.label("a table"); }
//!         _ => { ui.label("a form"); }
//!     });
//! # }).drop_without_applying_deltas();
//! ```

use std::collections::{BTreeMap, BTreeSet};

use egui::emath::GuiRounding as _;
use egui::{
    vec2, CornerRadius, CursorIcon, Pos2, Rect, Sense, Ui, UiBuilder, WidgetInfo, WidgetType,
};
use serde::{Deserialize, Serialize};

use crate::press;
use crate::theme::Look;

/// The room between two panes.
const GAP: f32 = 5.0;
/// How far beside it a border can be taken hold of.
const REACH: f32 = 2.0;

/// The sizes of a window's panes, and the closed ones, by their names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panes {
    sizes: BTreeMap<String, f32>,
    closed: BTreeSet<String>,
}

impl Panes {
    /// This pane is open.
    #[must_use]
    pub fn is_open(&self, name: &str) -> bool {
        !self.closed.contains(name)
    }

    /// Opens a pane or closes it.
    pub fn open(&mut self, name: &str, open: bool) {
        if open {
            self.closed.remove(name);
        } else {
            self.closed.insert(name.to_owned());
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pane<'a> {
    name: &'a str,
    /// Its size until the person says otherwise; nothing for the one that takes the rest.
    size: Option<f32>,
    least: f32,
}

/// A row of panes, or a column of them.
#[must_use = "panes are drawn by `show`"]
#[derive(Clone, Debug)]
pub struct Split<'a> {
    down: bool,
    panes: Vec<Pane<'a>>,
}

impl<'a> Split<'a> {
    /// Panes side by side.
    pub fn across() -> Self {
        Self {
            down: false,
            panes: Vec::new(),
        }
    }

    /// Panes one over the other.
    pub fn down() -> Self {
        Self {
            down: true,
            panes: Vec::new(),
        }
    }

    /// The next pane, which is this wide (or high) until the person draws its border. Its name is
    /// its own in the whole window.
    pub fn pane(mut self, name: &'a str, size: f32) -> Self {
        self.panes.push(Pane {
            name,
            size: Some(size),
            least: (size * 0.4).min(160.0),
        });
        self
    }

    /// The next pane, which takes the room the others leave. There is one of them.
    pub fn rest(mut self, name: &'a str) -> Self {
        self.panes.push(Pane {
            name,
            size: None,
            least: 160.0,
        });
        self
    }

    /// Draws the open panes in all the room there is: `add` fills each, told by its name.
    pub fn show(self, ui: &mut Ui, state: &mut Panes, mut add: impl FnMut(&mut Ui, &str)) {
        let look = Look::of(ui);
        let rect = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(rect);
        let ppp = ui.pixels_per_point();
        let open: Vec<Pane<'_>> = self
            .panes
            .iter()
            .filter(|p| state.is_open(p.name))
            .copied()
            .collect();
        let along = |r: Rect| if self.down { r.height() } else { r.width() };
        #[allow(clippy::cast_precision_loss)] // a handful of panes
        let room = along(rect) - GAP * open.len().saturating_sub(1) as f32;
        let sizes = self.sizes(&open, state, room);
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, look.page);

        let part = |from: f32, size: f32| {
            let (a, b) = (
                from.round_to_pixels(ppp),
                (from + size).round_to_pixels(ppp),
            );
            if self.down {
                Rect::from_x_y_ranges(rect.x_range(), a..=b)
            } else {
                Rect::from_x_y_ranges(a..=b, rect.y_range())
            }
        };
        let mut from = if self.down { rect.min.y } else { rect.min.x };
        let rest = open.iter().position(|p| p.size.is_none());
        // What the pane that takes the rest can give to one that is made larger.
        let spare = rest.or(open.len().checked_sub(1)).map_or(0.0, |r| {
            let over: f32 = sizes[r] - open[r].least;
            over.max(0.0)
        });
        let mut borders = Vec::new();
        for (i, pane) in open.iter().enumerate() {
            let place = part(from, sizes[i]);
            from += sizes[i];
            ui.painter()
                .rect_filled(place, CornerRadius::ZERO, look.panel);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(("pane", pane.name))
                    .max_rect(place),
            );
            child.set_clip_rect(place.intersect(ui.clip_rect()));
            add(&mut child, pane.name);
            if i + 1 < open.len() {
                // A border sizes the pane on the side away from the one that takes the rest.
                let sized = if rest.is_some_and(|r| r <= i) {
                    i + 1
                } else {
                    i
                };
                borders.push((part(from, GAP), sized, sized == i));
                from += GAP;
            }
        }
        // The borders come last: they reach a little over the panes.
        for (place, sized, before) in borders {
            let pane = open[sized];
            let grip = place.expand2(if self.down {
                vec2(0.0, REACH)
            } else {
                vec2(REACH, 0.0)
            });
            let id = ui.id().with(("border", pane.name));
            let cursor = if self.down {
                CursorIcon::ResizeVertical
            } else {
                CursorIcon::ResizeHorizontal
            };
            let hold = ui.interact(grip, id, Sense::CLICK | Sense::DRAG);
            hold.widget_info(|| {
                WidgetInfo::labeled(
                    WidgetType::ResizeHandle,
                    true,
                    format!("border of {}", pane.name),
                )
            });
            let place_of = |p: Pos2| if self.down { p.y } else { p.x };
            if let Some(p) = hold
                .interact_pointer_pos()
                .filter(|_| hold.is_pointer_button_down_on())
                .filter(|_| ui.input(|i| i.pointer.primary_down()))
            {
                let grab = id.with("grab");
                if ui.input(|i| i.pointer.primary_pressed()) {
                    ui.data_mut(|d| d.insert_temp(grab, (place_of(p), sizes[sized])));
                }
                if let Some((start, size)) = ui.data(|d| d.get_temp::<(f32, f32)>(grab)) {
                    let by = place_of(p) - start;
                    let size = if before { size + by } else { size - by };
                    let size = size.min(sizes[sized] + spare).max(pane.least).round();
                    if by != 0.0 && state.sizes.insert(pane.name.to_owned(), size) != Some(size) {
                        ui.ctx().request_repaint();
                    }
                }
            }
            if press::twice(&hold) {
                state.sizes.remove(pane.name);
                ui.ctx().request_repaint();
            }
            let held = hold.is_pointer_button_down_on();
            if held || hold.hovered() {
                let line = if self.down {
                    place.shrink2(vec2(0.0, 1.5))
                } else {
                    place.shrink2(vec2(1.5, 0.0))
                };
                let color = if held { look.accent } else { look.faint };
                ui.painter().rect_filled(line, CornerRadius::ZERO, color);
            }
            hold.on_hover_and_drag_cursor(cursor);
        }
    }

    /// The sizes of the open panes in so much room: as the person drew them, or less where they
    /// don't all fit.
    fn sizes(&self, open: &[Pane<'_>], state: &Panes, room: f32) -> Vec<f32> {
        let mut sizes: Vec<f32> = open
            .iter()
            .map(|p| {
                let size = state.sizes.get(p.name).copied().or(p.size);
                size.filter(|_| p.size.is_some()).unwrap_or(p.least)
            })
            .collect();
        let total: f32 = sizes.iter().sum();
        let spare = room - total;
        if spare >= 0.0 {
            // To the one that takes the rest, or the last where that one is closed.
            let at = open.iter().position(|p| p.size.is_none());
            if let Some(size) = at.or(open.len().checked_sub(1)).map(|i| &mut sizes[i]) {
                *size += spare;
            }
            return sizes;
        }
        // Each gives of what it has over its least, and all alike when that isn't enough.
        let over: f32 = open
            .iter()
            .zip(&sizes)
            .map(|(p, s)| (s - p.least).max(0.0))
            .sum();
        let give = if over > 0.0 {
            (-spare / over).min(1.0)
        } else {
            0.0
        };
        for (p, s) in open.iter().zip(&mut sizes) {
            *s -= (*s - p.least).max(0.0) * give;
        }
        let total: f32 = sizes.iter().sum();
        if total > room {
            let share = (room / total).max(0.0);
            for s in &mut sizes {
                *s *= share;
            }
        }
        sizes
    }
}
