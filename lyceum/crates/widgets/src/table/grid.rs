//! Where a table's cells are on the screen.

use std::ops::Range;

use egui::emath::GuiRounding as _;
use egui::{pos2, vec2, Pos2, Rect};

use super::picked::Spot;
use crate::scroll::BAR;
use crate::theme::ROW;

/// The height of the columns' titles.
pub(super) const HEAD: f32 = 26.0;
/// The width of the rows' marks.
pub(super) const GUTTER: f32 = 22.0;

/// A column that is shown.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shown {
    /// Its place among the table's own columns.
    pub index: usize,
    /// How wide it is.
    pub width: f32,
    /// Its left edge: from the gutter for one that stays in view, from the first that doesn't for
    /// the others.
    pub x: f64,
}

/// The table's places for one frame.
#[derive(Clone, Debug)]
pub(super) struct Grid {
    /// The titles.
    pub head: Rect,
    /// The rows in view, their marks included.
    pub body: Rect,
    /// The shown columns, those that stay in view first.
    pub shown: Vec<Shown>,
    /// How many of them stay in view.
    pub stuck: usize,
    /// The room of the rows' marks.
    pub gutter: f32,
    /// Where the columns that move begin.
    pub free: f32,
    /// How wide the columns that move are, together.
    pub wide: f64,
    /// How many rows there are.
    pub rows: usize,
    /// How much of the rows is above, and of the moving columns to the left of, what is seen.
    pub top: f64,
    pub left: f64,
    ppp: f32,
}

impl Grid {
    /// The places in `rect` of so many rows and these columns: each its place among the table's
    /// own, and its width.
    pub fn new(
        rect: Rect,
        columns: impl Iterator<Item = (usize, f32)>,
        stuck: usize,
        gutter: bool,
        rows: usize,
        ppp: f32,
    ) -> Self {
        let gutter = if gutter { GUTTER } else { 0.0 };
        let mut shown = Vec::new();
        let mut x = 0.0;
        let mut still = 0.0;
        for (at, (index, width)) in columns.enumerate() {
            if at == stuck {
                still = x;
                x = 0.0;
            }
            let width = width.round_to_pixels(ppp);
            shown.push(Shown { index, width, x });
            x += f64::from(width);
        }
        let (mut stuck, mut wide) = (stuck, x);
        if shown.len() <= stuck {
            (still, wide) = (x, 0.0);
        }
        // Columns that stay in view leave room for one that moves, or none of them stays.
        let room = rect.width() - gutter - BAR;
        #[allow(clippy::cast_possible_truncation)] // a width on the screen
        let mut stay = still as f32;
        if stay > room - 80.0 && stuck < shown.len() {
            for s in &mut shown[stuck..] {
                s.x += still;
            }
            wide += still;
            (stuck, stay) = (0, 0.0);
        }
        let free = rect.min.x + gutter + stay;
        let lying = wide > f64::from(rect.max.x - BAR - free);
        let head = Rect::from_min_size(rect.min, vec2(rect.width(), HEAD));
        let body = Rect::from_min_max(
            pos2(rect.min.x, head.max.y),
            pos2(rect.max.x - BAR, rect.max.y - if lying { BAR } else { 0.0 }),
        );
        Self {
            head,
            body,
            shown,
            stuck,
            gutter,
            free,
            wide,
            rows,
            top: 0.0,
            left: 0.0,
            ppp,
        }
    }

    /// How much of the rows is seen at once.
    pub fn high(&self) -> f64 {
        f64::from(self.body.height())
    }

    /// How high all rows are.
    pub fn tall(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)] // far fewer rows than a double counts
        let rows = self.rows as f64;
        rows * f64::from(ROW)
    }

    /// The part of the cells that moves sideways.
    pub fn moving(&self) -> Rect {
        Rect::from_min_max(pos2(self.free, self.body.min.y), self.body.max)
    }

    /// The part of the cells that stays, the rows' marks included.
    pub fn staying(&self) -> Rect {
        Rect::from_min_max(self.body.min, pos2(self.free, self.body.max.y))
    }

    /// A point of the content on the screen.
    fn on_screen(&self, from: f32, v: f64) -> f32 {
        #[allow(clippy::cast_possible_truncation)] // a place on the screen, or just beside it
        let v = v.clamp(-1e6, 1e6) as f32;
        (from + v).round_to_pixels(self.ppp)
    }

    /// The upper edge of a row.
    pub fn y(&self, row: usize) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let y = row as f64 * f64::from(ROW);
        self.on_screen(self.body.min.y, y - self.top)
    }

    /// The left edge of a column, as shown.
    pub fn x(&self, column: usize) -> f32 {
        let Some(s) = self.shown.get(column) else {
            return self
                .shown
                .last()
                .map_or(self.free, |s| self.x(self.shown.len() - 1) + s.width);
        };
        if column < self.stuck {
            self.on_screen(self.body.min.x + self.gutter, s.x)
        } else {
            self.on_screen(self.free, s.x - self.left)
        }
    }

    /// A cell's place.
    pub fn cell(&self, s: Spot) -> Rect {
        let x = self.x(s.column);
        let width = self.shown.get(s.column).map_or(0.0, |c| c.width);
        Rect::from_min_max(pos2(x, self.y(s.row)), pos2(x + width, self.y(s.row + 1)))
    }

    /// The part of the cells this column is clipped to.
    pub fn clip(&self, column: usize) -> Rect {
        if column < self.stuck {
            self.staying()
        } else {
            self.moving()
        }
    }

    /// The rows in view, the last perhaps only in part.
    pub fn rows_seen(&self) -> Range<usize> {
        let first = whole(self.top / f64::from(ROW));
        let last = whole(((self.top + self.high()) / f64::from(ROW)).ceil());
        first.min(self.rows)..last.min(self.rows)
    }

    /// The columns in view, as shown.
    pub fn columns_seen(&self) -> impl Iterator<Item = usize> + '_ {
        let (body, moving) = (self.body, self.moving());
        (0..self.shown.len()).filter(move |c| {
            let x = self.x(*c);
            let end = x + self.shown[*c].width;
            if *c < self.stuck {
                x < body.max.x
            } else {
                end > moving.min.x && x < moving.max.x
            }
        })
    }

    /// The row at this height, if there is one.
    pub fn row_at(&self, y: f32) -> Option<usize> {
        let row = whole(((f64::from(y - self.body.min.y)) + self.top) / f64::from(ROW));
        (row < self.rows).then_some(row)
    }

    /// The column, as shown, at this place across.
    pub fn column_at(&self, x: f32) -> Option<usize> {
        self.columns_seen().find(|c| {
            let left = self.x(*c);
            let seen = if *c < self.stuck {
                left
            } else {
                left.max(self.free)
            };
            (seen..left + self.shown[*c].width).contains(&x)
        })
    }

    /// The cell nearest to a point: a block is drawn past the edge.
    pub fn nearest(&self, p: Pos2) -> Spot {
        // Not `clamp`: a table may have no room at all.
        let y = p.y.min(self.body.max.y - 1.0).max(self.body.min.y);
        let x = p.x.min(self.body.max.x - 1.0);
        let x = x.max(self.body.min.x + self.gutter);
        Spot {
            row: self
                .row_at(y)
                .unwrap_or_else(|| self.rows.saturating_sub(1)),
            column: self
                .column_at(x)
                .unwrap_or_else(|| self.shown.len().saturating_sub(1)),
        }
    }
}

/// So many whole things: never less than none.
pub(crate) fn whole(v: f64) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // not a number and less than nought are nought, and there are far fewer than a word counts
    let n = v.max(0.0) as usize;
    n
}
