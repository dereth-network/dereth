//! Where the lines of an outline stand, and how their words are set.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use egui::{pos2, vec2, Color32, Galley, Painter, Pos2, Rect};

use super::{Gap, Line, Outline, OutlineState};
use crate::text::{self, Run, FIND};
use crate::theme::{self, Look, Mark, PAD, ROW};

/// How far in the lines begin: their marks stand before them.
pub(super) const IN: f32 = 20.0;
/// How much farther those under a heading.
pub(super) const UNDER: f32 = 14.0;
/// The room between a label and its text, and between a line and what stands at its right.
pub(super) const APART: f32 = 10.0;
/// The widest a column of labels gets.
const LABELS: f32 = 130.0;
/// The room above a heading: there a line can be added to what is above it.
pub(super) const ABOVE: f32 = 19.0;
/// The room above and below the box a line is typed in, and the parts of one that is open.
pub(super) const AROUND: f32 = 4.0;
/// The room for the arrow at the end of a line that names a thing.
pub(super) const WAY: f32 = 24.0;
/// What brings back a line that is gone.
pub(super) const BACK: &str = "Restore";

/// How high the lines are, and what that was measured for.
#[derive(Clone, Debug, Default)]
pub(super) struct Laid {
    of: u64,
    /// Where each begins, and where the last ends.
    pub tops: Vec<f32>,
    /// How wide the widest label is.
    pub labels: f32,
    /// The height of each line that is read whole, in this width.
    high: HashMap<u64, f32>,
    width: u32,
}

/// Where the lines stand in a frame: below one the parts of it are open, and after one there is
/// the box that another is typed in.
pub(super) struct Places<'a> {
    pub from: Pos2,
    pub width: f32,
    pub laid: &'a [f32],
    /// The room above each line.
    pub above: &'a dyn Fn(usize) -> f32,
    /// The line that is open, and how high its parts are.
    pub open: Option<(usize, f32)>,
    /// The box comes after so many lines, and is so high.
    pub boxed: Option<(usize, f32)>,
}

impl Places<'_> {
    /// How high the line `n` is while it isn't open.
    fn own(&self, n: usize) -> f32 {
        self.laid[n + 1] - self.laid[n] - (self.above)(n)
    }

    /// Where the room of the line `n` begins, or where that of the last one ends.
    pub fn top(&self, n: usize) -> f32 {
        let mut y = self.laid.get(n).copied().unwrap_or(0.0);
        if let Some((open, high)) = self.open.filter(|o| o.0 < n) {
            y += high + ROW - self.own(open);
        }
        if let Some((_, high)) = self.boxed.filter(|b| b.0 <= n) {
            y += high;
        }
        self.from.y + y
    }

    /// Where the line `n` is. One that is open is short: its parts say all there is to read.
    pub fn line(&self, n: usize) -> Rect {
        let from = self.top(n) + (self.above)(n);
        let open = self.open.is_some_and(|o| o.0 == n);
        let high = if open { ROW } else { self.own(n) };
        Rect::from_min_size(pos2(self.from.x, from), vec2(self.width, high))
    }

    /// Where the line `n` ends with its parts.
    pub fn end(&self, n: usize) -> f32 {
        let parts = self.open.filter(|o| o.0 == n).map_or(0.0, |o| o.1);
        self.line(n).max.y + parts
    }

    /// The line at this height.
    pub fn at(&self, y: f32) -> Option<usize> {
        let mut all = 0..self.laid.len().saturating_sub(1);
        all.find(|n| self.line(*n).y_range().contains(y))
    }
}

/// Where the parts of a line stand, from its left end.
pub(super) struct Columns {
    pub label: f32,
    pub text: f32,
    /// How wide the text can be.
    pub wide: f32,
    /// Where what stands at its right begins.
    pub right: f32,
}

impl Outline<'_> {
    /// The room above the line `n`: a heading has some.
    pub(super) fn above(&self, n: usize) -> f32 {
        match self.lines.get(n) {
            Some(line) if line.head && n > 0 => ABOVE,
            _ => 0.0,
        }
    }

    /// The line that shows its parts.
    pub(super) fn opened(&self, state: &OutlineState) -> Option<usize> {
        let opens = |n: &usize| self.lines.get(*n).is_some_and(Line::opens);
        state.open.filter(opens)
    }

    /// The part that the line `n` is in: a heading and what is under it.
    pub(super) fn part(&self, n: usize) -> std::ops::Range<usize> {
        let is_head = |i: &usize| self.lines[*i].head;
        let first = (0..=n).rev().find(is_head).unwrap_or(0);
        let next = (n + 1..self.lines.len()).find(is_head);
        first..next.unwrap_or(self.lines.len())
    }

    pub(super) fn can_add(&self) -> bool {
        self.offers.is_some() && !self.locked
    }

    /// Where the box is that a line is typed in.
    pub(super) fn gap(&self, state: &OutlineState) -> Option<Gap> {
        let a = state.adding.as_ref().filter(|_| self.can_add())?;
        let end = self.lines.len().checked_sub(1);
        let own = a.after.zip(end).map(|(after, end)| after.min(end));
        // At the end of all another part begins, and without a heading nothing can stand under one.
        let head = self.heads.is_some() && (a.head || own.is_none());
        let after = match own {
            Some(n) if head => Some(self.part(n).end - 1),
            Some(n) => Some(n),
            None => end,
        };
        Some(Gap {
            after,
            head,
            last: after == end && (own.is_none() || head),
        })
    }

    /// After how many lines the box stands, and how high it is.
    pub(super) fn boxed(&self, state: &OutlineState) -> Option<(usize, f32)> {
        let gap = self.gap(state)?;
        let why = state.adding.as_ref().is_some_and(|a| a.why.is_some());
        let high = FIND + 2.0 * AROUND + if why { ROW - 2.0 } else { 0.0 };
        Some((gap.after.map_or(0, |n| n + 1), high))
    }

    /// The box is at the end of all lines.
    pub(super) fn ends_with_box(&self, state: &OutlineState) -> bool {
        self.gap(state).is_some_and(|g| g.last)
    }

    /// There is nothing to show but the words for that.
    pub(super) fn is_empty(&self, state: &OutlineState) -> bool {
        self.lines.is_empty() && !self.empty.is_empty() && self.gap(state).is_none()
    }

    /// The height of what stands below all lines: where one can be added.
    pub(super) fn rest(&self, state: &OutlineState) -> f32 {
        let boxed = self.ends_with_box(state);
        let empty = if self.is_empty(state) { ROW } else { 0.0 };
        let part = if self.heads.is_some() && !self.lines.is_empty() {
            ABOVE
        } else {
            0.0
        };
        let add = if boxed { 0.0 } else { ROW + 4.0 };
        if self.can_add() {
            empty + part + add
        } else {
            empty
        }
    }

    /// Works out how high each line is, unless that is known.
    pub(super) fn measure(&self, painter: &Painter, laid: &mut Laid, width: f32) {
        let mut all = std::hash::DefaultHasher::new();
        width.to_bits().hash(&mut all);
        painter.pixels_per_point().to_bits().hash(&mut all);
        for line in self.lines {
            line.reads(&mut all);
        }
        let of = all.finish();
        if laid.of == of && laid.tops.len() == self.lines.len() + 1 {
            return;
        }
        laid.of = of;
        if laid.width != width.to_bits() {
            laid.width = width.to_bits();
            laid.high.clear();
        }
        laid.labels = 0.0;
        let mut last = "";
        for line in self.lines.iter().filter(|l| !l.head) {
            if *line.label != *last {
                let label = line.label.to_string();
                let words = painter.layout_no_wrap(label, theme::text(), Color32::PLACEHOLDER);
                laid.labels = laid.labels.max(words.size().x.min(LABELS).ceil());
            }
            last = &line.label;
        }
        let known = std::mem::take(&mut laid.high);
        laid.tops.clear();
        let mut y = 0.0;
        for (n, line) in self.lines.iter().enumerate() {
            laid.tops.push(y);
            y += self.above(n);
            if !self.wrapped {
                y += ROW;
                continue;
            }
            let mut own = std::hash::DefaultHasher::new();
            line.reads(&mut own);
            laid.labels.to_bits().hash(&mut own);
            let own = own.finish();
            let high = known.get(&own).copied().unwrap_or_else(|| {
                let columns = self.columns(painter, laid.labels, width, line);
                let words = self.words(painter, Look::when(false), line, columns.wide, false);
                let first = words.rows.first().map_or(0.0, |r| r.height());
                words.size().y - first + ROW
            });
            laid.high.insert(own, high);
            y += high;
        }
        laid.tops.push(y);
    }

    /// Where the parts of a line stand, in a `width` and with `labels` so wide.
    pub(super) fn columns(
        &self,
        painter: &Painter,
        labels: f32,
        width: f32,
        line: &Line<'_>,
    ) -> Columns {
        let under = self.heads.is_some() && !line.head;
        let label = if under { IN + UNDER } else { IN };
        let text = if line.head || labels == 0.0 || line.label.is_empty() {
            label
        } else {
            label + labels + APART
        };
        let gone = line.is_gone();
        let mut right = width - if line.leads && !gone { WAY } else { PAD };
        let aside = if gone && !self.locked {
            BACK
        } else {
            &line.note
        };
        if !aside.is_empty() {
            let aside = aside.to_owned();
            let words = painter.layout_no_wrap(aside, theme::small(), Color32::PLACEHOLDER);
            right -= words.size().x.ceil();
        }
        let room = right - text - if aside.is_empty() { 0.0 } else { APART };
        Columns {
            label,
            text,
            wide: room.max(20.0),
            right,
        }
    }

    /// The words of a line that stand together: its text and what else there is to say, of a
    /// heading its label first. In `one` line where it must be.
    pub(super) fn words(
        &self,
        painter: &Painter,
        look: &Look,
        line: &Line<'_>,
        width: f32,
        one: bool,
    ) -> Arc<Galley> {
        let gone = line.is_gone();
        let ink = match line.mark {
            _ if line.door => look.accent,
            Some(Mark::Gone | Mark::Later) => look.weak,
            _ => look.text,
        };
        // A line that is of a sort and no more is that.
        let (label, text) = match (line.head, line.text.is_empty()) {
            (true, false) => (&*line.label, &*line.text),
            (_, true) => ("", &*line.label),
            (false, false) => ("", &*line.text),
        };
        let run = Run {
            text,
            bold: (line.strong || line.head) && !gone,
            small: false,
            color: ink,
            space: APART - 3.0,
        };
        let label = Run {
            text: label,
            color: look.weak,
            ..run
        };
        let more = Run {
            text: &line.more,
            bold: false,
            small: true,
            color: look.weak,
            ..run
        };
        let struck = gone.then_some(look.gone.ink);
        text::lay(
            painter,
            &[label, run, more],
            struck,
            width,
            one || !self.wrapped,
        )
    }
}

impl Line<'_> {
    /// Everything that says how high it is.
    fn reads(&self, to: &mut impl Hasher) {
        (&self.label, &self.text, &self.more, &self.note).hash(to);
        (self.head, self.strong, self.leads, self.is_gone()).hash(to);
    }
}
