//! Which cells of a table are chosen: the cursor's, and the blocks around and beside it.
//!
//! Rows and columns are counted as they are shown, from nought. A block has the corner it was
//! begun at and the corner that moves; the cursor is the one cell that typing goes into, and may
//! walk inside its block.

/// A cell by its place on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spot {
    /// Its row.
    pub row: usize,
    /// Its column, as shown from the left.
    pub column: usize,
}

/// A block of cells, its first and last row and column included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// Its upper left cell.
    pub first: Spot,
    /// Its lower right cell.
    pub last: Spot,
}

impl Block {
    /// The block with these two corners.
    #[must_use]
    pub fn between(a: Spot, b: Spot) -> Self {
        Self {
            first: Spot {
                row: a.row.min(b.row),
                column: a.column.min(b.column),
            },
            last: Spot {
                row: a.row.max(b.row),
                column: a.column.max(b.column),
            },
        }
    }

    /// The cell is in it.
    #[must_use]
    pub fn has(&self, s: Spot) -> bool {
        (self.first.row..=self.last.row).contains(&s.row)
            && (self.first.column..=self.last.column).contains(&s.column)
    }

    /// How many rows it has.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.last.row - self.first.row + 1
    }

    /// How many columns it has.
    #[must_use]
    pub fn columns(&self) -> usize {
        self.last.column - self.first.column + 1
    }

    /// It is one cell.
    #[must_use]
    pub fn is_one(&self) -> bool {
        self.first == self.last
    }

    /// What is left of it without another: what is above that, on its sides and below it.
    fn without(self, other: Block) -> Vec<Block> {
        let (first, last) = (self.first, self.last);
        let top = first.row.max(other.first.row);
        let bottom = last.row.min(other.last.row);
        let left = first.column.max(other.first.column);
        let right = last.column.min(other.last.column);
        if top > bottom || left > right {
            return vec![self];
        }
        let mut parts = Vec::new();
        let mut add = |rows: (usize, usize), columns: (usize, usize)| {
            let [first, last] = [(rows.0, columns.0), (rows.1, columns.1)]
                .map(|(row, column)| Spot { row, column });
            parts.push(Block { first, last });
        };
        if first.row < top {
            add((first.row, top - 1), (first.column, last.column));
        }
        if first.column < left {
            add((top, bottom), (first.column, left - 1));
        }
        if right < last.column {
            add((top, bottom), (right + 1, last.column));
        }
        if bottom < last.row {
            add((bottom + 1, last.row), (first.column, last.column));
        }
        parts
    }
}

/// A step of the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// So many rows up (less than nought) or down.
    Rows(isize),
    /// So many columns left or right.
    Columns(isize),
    /// To the first row, or the last.
    RowEnd(bool),
    /// To the first column, or the last.
    ColumnEnd(bool),
    /// To the first cell, or the last.
    Corner(bool),
}

/// The chosen cells.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Picked {
    /// The cell typing goes into.
    pub cursor: Spot,
    /// The corner the block was begun at.
    from: Spot,
    /// The corner that moves.
    to: Spot,
    /// The blocks chosen before this one, with Ctrl.
    pub more: Vec<Block>,
    /// There is no cell to choose.
    none: bool,
}

impl Picked {
    /// The block around the cursor.
    pub fn block(&self) -> Block {
        Block::between(self.from, self.to)
    }

    /// Every block, the cursor's last.
    pub fn blocks(&self) -> impl Iterator<Item = Block> + '_ {
        let count = if self.none { 0 } else { self.more.len() + 1 };
        self.more.iter().copied().chain([self.block()]).take(count)
    }

    /// Only this cell.
    pub fn put(&mut self, s: Spot) {
        self.more.clear();
        self.set(s, s);
    }

    /// A block begun at `from` and drawn to `to`, the cursor where it began.
    pub fn set(&mut self, from: Spot, to: Spot) {
        self.cursor = from;
        self.from = from;
        self.to = to;
        self.none = false;
    }

    /// The block's moving corner is `to`.
    pub fn stretch(&mut self, to: Spot) {
        // A cursor that walked in its block begins a new one where it is.
        self.from = self.cursor;
        self.to = to;
    }

    /// Each block goes from the first column to `last`; the cursor stays.
    pub fn widen(&mut self, last: usize) {
        (self.from.column, self.to.column) = (0, last);
        for b in &mut self.more {
            (b.first.column, b.last.column) = (0, last);
        }
    }

    /// The corner that moves.
    pub fn head(&self) -> Spot {
        if self.cursor == self.from {
            self.to
        } else {
            self.cursor
        }
    }

    /// The block from `from` to `to` is chosen beside the others; or it is taken out of them when
    /// it was chosen already, as long as something is left. Says whether it is chosen now.
    pub fn toggle(&mut self, from: Spot, to: Spot) -> bool {
        let block = Block::between(from, to);
        let chosen = |b: Block| b.has(block.first) && b.has(block.last);
        if !self.blocks().any(chosen) {
            self.more.push(self.block());
            self.set(from, to);
            return true;
        }
        let mut left: Vec<Block> = self.blocks().flat_map(|b| b.without(block)).collect();
        if let Some(last) = left.pop() {
            self.more = left;
            self.set(last.first, last.last);
        }
        false
    }

    /// The chosen cells as blocks of which none lies over another.
    pub fn apart(&self) -> Vec<Block> {
        let mut all: Vec<Block> = Vec::new();
        for block in self.blocks() {
            let mut parts = vec![block];
            for b in &all {
                parts = parts.into_iter().flat_map(|p| p.without(*b)).collect();
            }
            all.append(&mut parts);
        }
        all
    }

    /// Kept inside a table of so many rows and columns. In one without any nothing is chosen.
    pub fn keep(&mut self, rows: usize, columns: usize) {
        self.none = rows == 0 || columns == 0;
        let inside = |s: Spot| Spot {
            row: s.row.min(rows.saturating_sub(1)),
            column: s.column.min(columns.saturating_sub(1)),
        };
        self.cursor = inside(self.cursor);
        self.from = inside(self.from);
        self.to = inside(self.to);
        self.more
            .retain(|b| b.first.row < rows && b.first.column < columns);
        for b in &mut self.more {
            b.last = inside(b.last);
        }
    }

    /// The rows with a chosen cell, in order, as runs of first and last.
    pub fn rows(&self) -> Vec<(usize, usize)> {
        runs(self.blocks().map(|b| (b.first.row, b.last.row)).collect())
    }

    /// The columns with a chosen cell, in order, as runs of first and last.
    pub fn columns(&self) -> Vec<(usize, usize)> {
        runs(
            self.blocks()
                .map(|b| (b.first.column, b.last.column))
                .collect(),
        )
    }

    /// The next cell after a value was typed: down (or up), or to the right (or left). Inside a
    /// block of more than one cell the cursor goes around in it.
    pub fn after(&mut self, down: bool, back: bool, rows: usize, columns: usize) {
        let block = self.block();
        if block.is_one() || !block.has(self.cursor) {
            let c = self.cursor;
            let next = match (down, back) {
                (true, false) => Spot {
                    row: (c.row + 1).min(rows.saturating_sub(1)),
                    ..c
                },
                (true, true) => Spot {
                    row: c.row.saturating_sub(1),
                    ..c
                },
                (false, false) if c.column + 1 < columns => Spot {
                    column: c.column + 1,
                    ..c
                },
                // Past the last column the next row begins.
                (false, false) if c.row + 1 < rows => Spot {
                    row: c.row + 1,
                    column: 0,
                },
                (false, true) if c.column > 0 => Spot {
                    column: c.column - 1,
                    ..c
                },
                (false, true) if c.row > 0 => Spot {
                    row: c.row - 1,
                    column: columns.saturating_sub(1),
                },
                _ => c,
            };
            self.put(next);
            return;
        }
        let (high, wide) = (block.rows(), block.columns());
        let (r, c) = (
            self.cursor.row - block.first.row,
            self.cursor.column - block.first.column,
        );
        let all = high * wide;
        let at = if down { c * high + r } else { r * wide + c };
        let next = if back {
            (at + all - 1) % all
        } else {
            (at + 1) % all
        };
        let (r, c) = if down {
            (next % high, next / high)
        } else {
            (next / wide, next % wide)
        };
        self.cursor = Spot {
            row: block.first.row + r,
            column: block.first.column + c,
        };
    }
}

/// Where a step leads from `s`, in a table of so many rows and columns.
pub(crate) fn step(s: Spot, by: Step, rows: usize, columns: usize) -> Spot {
    let last = Spot {
        row: rows.saturating_sub(1),
        column: columns.saturating_sub(1),
    };
    match by {
        Step::Rows(n) => Spot {
            row: s.row.saturating_add_signed(n).min(last.row),
            ..s
        },
        Step::Columns(n) => Spot {
            column: s.column.saturating_add_signed(n).min(last.column),
            ..s
        },
        Step::RowEnd(end) => Spot {
            row: if end { last.row } else { 0 },
            ..s
        },
        Step::ColumnEnd(end) => Spot {
            column: if end { last.column } else { 0 },
            ..s
        },
        Step::Corner(end) => {
            if end {
                last
            } else {
                Spot::default()
            }
        }
    }
}

/// Runs joined where they touch, in order.
fn runs(mut all: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    all.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (a, b) in all {
        match out.last_mut() {
            Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}
