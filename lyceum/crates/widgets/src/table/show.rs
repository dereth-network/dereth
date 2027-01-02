//! The table on the screen: its frame from the events to the paint.

use egui::accesskit::Role;
use egui::{
    pos2, vec2, Align, Align2, CornerRadius, CursorIcon, Event, FontId, Frame, Id, Margin, Painter,
    PointerButton, Popup, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

use super::grid::{whole, Grid, HEAD};
use super::keys::{act, end, Act, End};
use super::open::{all_keys, Open};
use super::picked::{step, Block, Picked, Spot, Step};
use super::{
    block, Answer, Cell, Chosen, Columns, Edit, Edits, How, Refused, Rows, Side, Sort, Table,
};
use crate::icon::Icon;
use crate::menu;
use crate::offer::{self, Go};
use crate::parts::Parts;
use crate::press::{self, Press};
use crate::scroll::{self, Place};
use crate::text::{self, one_line};
use crate::theme::{self, Look, Mark, PAD, ROW};
use crate::tick::tick;

/// Where a table stands: kept by the program from frame to frame, one for each table.
#[derive(Clone, Debug, Default)]
pub struct TableState {
    /// The columns as the person arranged them. Worth keeping between starts.
    pub columns: Columns,
    /// The order asked for by a column's title; the program puts its rows in it.
    pub sort: Option<Sort>,
    picked: Picked,
    top: Place,
    left: Place,
    open: Option<Open>,
    /// Events that came after a value was taken, for the next frame.
    waiting: Vec<Event>,
    /// This cell is brought into view.
    reveal: Option<Spot>,
    /// The column a run of Tabs began in: Enter leads back to it.
    along_from: Option<usize>,
    drag: Option<Drag>,
    waits: Option<Press>,
    /// The columns shown last, by their place among the table's own.
    seen: Vec<usize>,
}

/// What the pointer holds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Cells,
    Rows,
    /// A column's right edge, and how far from it the pointer took hold.
    Edge(usize, f32),
    /// A column's title, as shown.
    Title(usize),
}

impl TableState {
    /// The cell typing goes into: its row, and its column by its place in the table's own. A
    /// table without rows has its cursor in the first one all the same.
    #[must_use]
    pub fn cursor(&self) -> (usize, usize) {
        let c = self.picked.cursor;
        (c.row, self.seen.get(c.column).copied().unwrap_or(0))
    }

    /// Puts the cursor in this row and brings it into view.
    pub fn go_to_row(&mut self, row: usize) {
        let to = Spot {
            row,
            ..self.picked.cursor
        };
        self.picked.put(to);
        self.reveal = Some(to);
    }

    /// Chooses these rows whole and brings the first into view.
    pub fn choose_rows(&mut self, first: usize, last: usize) {
        self.go_to_row(first);
        let end = Spot {
            row: last,
            column: self.seen.len().saturating_sub(1),
        };
        self.picked.set(
            Spot {
                row: first,
                column: 0,
            },
            end,
        );
    }

    /// The chosen rows, as runs of first and last.
    #[must_use]
    pub fn chosen_rows(&self) -> Vec<(usize, usize)> {
        self.picked.rows()
    }

    /// The chosen rows, when they are chosen from one end to the other: what is done then is done
    /// to them and not to their cells. The empty one of a table that [grows](Table::grows) can be
    /// among them.
    #[must_use]
    pub fn whole_rows(&self) -> Vec<usize> {
        let whole = |b: Block| b.columns() == self.seen.len();
        if !self.picked.blocks().all(whole) {
            return Vec::new();
        }
        let runs = self.picked.rows().into_iter();
        runs.flat_map(|(first, last)| first..=last).collect()
    }

    /// Chooses the rows as a whole in which the first cell is chosen, if that is so in all with a
    /// chosen cell; or else answers no, and so for one cell alone.
    fn choose_named(&mut self) -> bool {
        let first = self.seen.iter().position(|c| *c == 0);
        let blocks: Vec<Block> = self.picked.blocks().collect();
        let named = |b: &Block| {
            let across = b.first.column..=b.last.column;
            b.columns() == self.seen.len() || first.is_some_and(|f| across.contains(&f))
        };
        let one = match &blocks[..] {
            [] => true,
            [b] => b.is_one() || (b.rows() == 1 && b.columns() < self.seen.len()),
            _ => false,
        };
        if one || !blocks.iter().all(named) {
            return false;
        }
        self.picked.widen(self.seen.len() - 1);
        true
    }

    /// The chosen cells, each of them once.
    #[must_use]
    pub fn chosen(&self) -> Vec<Chosen> {
        let own = |b: Block| self.seen.get(b.first.column..=b.last.column);
        let blocks = self.picked.apart().into_iter();
        blocks
            .map(|b| Chosen {
                rows: (b.first.row, b.last.row),
                columns: own(b).unwrap_or_default().to_vec(),
            })
            .collect()
    }

    /// A cell is being typed in.
    #[must_use]
    pub fn is_typing(&self) -> bool {
        self.open.is_some()
    }

    /// Closes the open cell and lets go of what was typed: the rows are others now.
    pub fn let_go(&mut self) {
        self.open = None;
        self.waiting.clear();
    }

    /// Where the view stands, kept within the rows and the columns.
    fn place(&mut self, grid: &mut Grid) {
        self.top.keep(grid.tall(), grid.high());
        self.left.keep(grid.wide, grid.moving().width().into());
        (grid.top, grid.left) = (self.top.0, self.left.0);
    }

    /// The columns agree with the table's, and the cursor stays in its column.
    fn agree(&mut self, table: &Table<'_>) {
        if self.columns == Columns::default() {
            self.columns = Columns::stuck(table.stuck);
        }
        self.columns.agree(table.columns);
        let same = self.seen.len() == self.columns.shown().count()
            && self
                .columns
                .shown()
                .zip(&self.seen)
                .all(|((i, _), s)| i == *s);
        if !same {
            let was = self.seen.get(self.picked.cursor.column).copied();
            self.seen = self.columns.shown().map(|(i, _)| i).collect();
            let column = was
                .and_then(|w| self.seen.iter().position(|i| *i == w))
                .unwrap_or(0);
            self.picked.put(Spot {
                row: self.picked.cursor.row,
                column,
            });
            self.open = None;
        }
        // A row that is on its way has its place already.
        let rows = table.rows + usize::from(table.busy);
        self.picked.keep(rows, self.seen.len());
        if self.open.as_ref().is_some_and(|o| o.at.row >= table.rows) {
            self.open = None;
        }
    }
}

/// Collects the values of one act, each asked about before it is taken.
struct Taking<'a, 't, 'c> {
    table: &'a Table<'t>,
    seen: &'a [usize],
    cell: &'a dyn Fn(usize, usize) -> Cell<'c>,
    edits: Edits,
}

impl<'a, 't, 'c> Taking<'a, 't, 'c> {
    fn new(
        how: How,
        table: &'a Table<'t>,
        seen: &'a [usize],
        cell: &'a dyn Fn(usize, usize) -> Cell<'c>,
    ) -> Self {
        Self {
            table,
            seen,
            cell,
            edits: Edits {
                how,
                cells: Vec::new(),
                refused: Vec::new(),
            },
        }
    }

    /// `text` is meant for the cell at `at`. Where a cell is locked, `tell` says so.
    fn put(&mut self, at: Spot, text: &str, tell: bool) {
        let ends = at.row >= self.table.rows && self.table.grows.is_none();
        let Some(&column) = self.seen.get(at.column).filter(|_| !ends) else {
            let own = self.seen.get(at.column).copied();
            let past = self.table.columns.len() + at.column.saturating_sub(self.seen.len());
            self.edits.refused.push(Refused {
                edit: Edit {
                    row: at.row,
                    column: own.unwrap_or(past),
                    text: text.to_owned(),
                },
                why: "the pasted data doesn't fit in the table".to_owned(),
            });
            return;
        };
        self.put_in(at.row, column, text, tell);
    }

    /// The same for the cell in the row `row` and the column `column`, by its place among the
    /// table's own.
    fn put_in(&mut self, row: usize, column: usize, text: &str, tell: bool) {
        let held = (self.cell)(row, column);
        if held.plain() == text {
            return;
        }
        let edit = Edit {
            row,
            column,
            text: text.to_owned(),
        };
        if held.locked {
            if tell {
                self.edits.refused.push(Refused {
                    edit,
                    why: "it can't be edited here".to_owned(),
                });
            }
            return;
        }
        match self.table.check.map_or(Ok(()), |c| c(row, column, text)) {
            Ok(()) => self.edits.cells.push(edit),
            Err(why) => self.edits.refused.push(Refused { edit, why }),
        }
    }

    fn done(self) -> Option<Edits> {
        (!self.edits.cells.is_empty() || !self.edits.refused.is_empty()).then_some(self.edits)
    }
}

impl Table<'_> {
    /// Draws the table in all the room there is and answers what was done with it. `cell` says
    /// what a cell holds: its row, and its column by its place among the table's columns.
    pub fn show<'c>(
        mut self,
        ui: &mut Ui,
        state: &mut TableState,
        cell: impl Fn(usize, usize) -> Cell<'c>,
    ) -> Answer {
        self.rows += usize::from(self.grows.is_some());
        let own = self.own();
        let cell = |row: usize, column: usize| match row < own {
            true => cell(row, column),
            false => Cell::default(),
        };
        let id = ui.make_persistent_id(self.id);
        let keys = id.with("keys");
        let had = ui.memory(|m| m.has_focus(keys));
        let ppp = ui.pixels_per_point();
        let rect = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(rect);
        state.agree(&self);

        let mut grid = Grid::new(
            rect,
            state.columns.shown(),
            state.columns.stuck_now(),
            self.marks.is_some(),
            self.rows,
            ppp,
        );
        state.place(&mut grid);

        // Under the cells and the scroll bars both.
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, Look::of(ui).paper);
        let response = ui.interact(grid.body, id.with("cells"), Sense::CLICK | Sense::DRAG);
        let mut answer = Answer {
            response,
            edits: None,
            rows: None,
            sorted: false,
            opened: None,
            moved: false,
        };
        // The keyboard is the table's as a whole.
        answer.response.id = keys;
        let was = state.picked.cursor;

        // A press on a title or outside of the table takes what is typed before anything else
        // comes of it: the rows may be others then. Beside the cells are only the scroll bars.
        let inside = Rect::from_min_max(grid.body.min, rect.max);
        if ui.input(|i| i.pointer.any_pressed())
            && !ui.rect_contains_pointer(inside)
            && !offer::are_pressed(ui.ctx())
            && state.open.as_ref().is_some_and(|o| o.why().is_none())
        {
            self.take(ui, keys, state, &cell, None, &mut answer.edits);
        }
        self.titles(ui, id, state, &grid, &cell, &mut answer);
        self.pointer(ui, keys, state, &grid, &cell, &mut answer);
        let ending = self.keys(ui, keys, state, &grid, &cell, &mut answer);

        // Where the view stands now, after everything that may have moved it.
        if !ui.input(|i| i.modifiers.ctrl || i.modifiers.command) {
            let by = scroll::wheel(ui, rect);
            state.top.0 -= f64::from(by.y);
            state.left.0 -= f64::from(by.x);
        }
        if let Some(to) = state.reveal.take() {
            let y = f64::from(ROW) * f64::from(u32::try_from(to.row).unwrap_or(u32::MAX));
            state.top.show(y, y + f64::from(ROW), grid.high());
            if let Some(s) = grid
                .shown
                .get(to.column)
                .filter(|_| to.column >= grid.stuck)
            {
                let room = f64::from(grid.moving().width());
                state.left.show(s.x, s.x + f64::from(s.width), room);
            }
        }
        let upright = Rect::from_min_max(
            pos2(grid.body.max.x, grid.body.min.y),
            pos2(rect.max.x, grid.body.max.y),
        );
        scroll::bar(
            ui,
            id.with("down"),
            upright,
            true,
            &mut state.top,
            grid.tall(),
        );
        let lying = Rect::from_min_max(
            pos2(grid.free, grid.body.max.y),
            pos2(grid.body.max.x, rect.max.y),
        );
        if lying.height() > 0.0 {
            scroll::bar(
                ui,
                id.with("across"),
                lying,
                false,
                &mut state.left,
                grid.wide,
            );
        }
        state.place(&mut grid);

        // Without this widget the table couldn't hold the keyboard; an open cell's field has it.
        if state.open.is_none() {
            let hold = ui.interact(grid.body, keys, Sense::focusable_noninteractive());
            hold.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "table"));
        }
        let focused = ui.memory(|m| m.has_focus(keys));
        self.paint(ui, id, state, &grid, &cell, focused);
        if focused && self.rows > 0 && !grid.shown.is_empty() {
            let on = state.picked.cursor;
            let place = grid.cell(on).intersect(grid.clip(on.column));
            menu::stands_at(ui.ctx(), keys, place);
        }
        let offer_clicked = state.open.is_some() && self.open_cell(ui, keys, state, &grid, focused);
        if let Some(ending) = ending.or(offer_clicked.then_some(End::Here)) {
            self.close(ui, keys, state, &grid, &cell, ending, &mut answer);
        }
        self.hints(ui, id, &grid, &cell, &answer.response);
        press::keep(
            ui,
            keys,
            rect,
            had || answer.response.is_pointer_button_down_on(),
        );

        let did = answer.edits.is_some() || answer.rows.is_some();
        if did || !(self.busy || state.waiting.is_empty()) || state.reveal.is_some() {
            // What was done is seen in the next frame.
            ui.ctx().request_repaint();
        }
        answer.moved = state.picked.cursor != was;
        answer
    }

    /// The titles: sorting, widths, order and the menu of the columns.
    fn titles<'c>(
        &self,
        ui: &mut Ui,
        id: Id,
        state: &mut TableState,
        grid: &Grid,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        answer: &mut Answer,
    ) {
        // A cell whose value can't be taken stays where it is, and so do the rows and the columns.
        let free = state.open.is_none();
        for at in grid.columns_seen().collect::<Vec<_>>() {
            let shown = grid.shown[at];
            let column = &self.columns[shown.index];
            let place = self.title_rect(grid, at);
            let title = ui.interact(
                place,
                id.with(("title", &*column.key)),
                Sense::CLICK | Sense::DRAG,
            );
            title.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &*column.title)
            });
            if title.clicked() && !free {
                state.reveal = state.open.as_ref().map(|o| o.at);
            } else if title.clicked() && column.sorts {
                state.sort = match state.sort.take() {
                    Some(s) if s.key == column.key && s.down => None,
                    Some(s) if s.key == column.key => Some(Sort { down: true, ..s }),
                    _ => Some(Sort {
                        key: column.key.to_string(),
                        down: false,
                    }),
                };
                answer.sorted = true;
                ui.ctx().request_repaint();
            }
            if title.drag_started_by(PointerButton::Primary) && free {
                state.drag = Some(Drag::Title(at));
            }
            if free {
                menu::on(&title, |ui| {
                    self.title_menu(ui, state, at, shown.index, answer);
                });
            }
            if let Some(hint) = &column.hint {
                title.on_hover_text(&**hint);
            }
        }
        // The edges lie over the titles.
        for at in grid.columns_seen().collect::<Vec<_>>() {
            let shown = grid.shown[at];
            let x = grid.x(at) + shown.width;
            if at >= grid.stuck && x < grid.free {
                continue;
            }
            let grip = Rect::from_min_max(
                pos2(x - 4.0, grid.head.min.y),
                pos2(x + 4.0, grid.head.max.y),
            );
            let edge = ui
                .interact(
                    grip,
                    id.with(("edge", &*self.columns[shown.index].key)),
                    Sense::CLICK | Sense::DRAG,
                )
                .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
            if edge.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
                let held = edge.interact_pointer_pos().map_or(0.0, |p| p.x - x);
                state.drag = Some(Drag::Edge(shown.index, held));
            }
            if press::twice(&edge) {
                let width = self.fitting(ui.painter(), grid, shown.index, cell);
                state.columns.set_width(shown.index, width);
                state.drag = None;
                ui.ctx().request_repaint();
            }
        }
        // A button at the end of the titles, for the menu that a right press opens anywhere.
        let corner = Rect::from_min_max(pos2(grid.body.max.x, grid.head.min.y), grid.head.max);
        let more = ui.interact(corner, id.with("columns"), Sense::click());
        more.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Columns"));
        if free {
            let below = egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END);
            menu::show(below, |ui| self.columns_menu(ui, state));
        }
        more.on_hover_text("Columns");

        match state.drag {
            Some(Drag::Edge(index, held)) => {
                if let (Some(p), Some(at)) = (
                    ui.input(|i| i.pointer.interact_pos()),
                    grid.shown.iter().position(|s| s.index == index),
                ) {
                    if state.columns.set_width(index, p.x - held - grid.x(at)) {
                        ui.ctx().request_repaint();
                    }
                }
                ui.set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            Some(Drag::Title(from)) if ui.input(|i| i.pointer.primary_released()) => {
                if let Some(to) = ui
                    .input(|i| i.pointer.interact_pos())
                    .map(|p| self.gap(grid, p.x))
                {
                    state.columns.go(from, to);
                }
                ui.ctx().request_repaint();
            }
            _ => {}
        }
        if !ui.input(|i| i.pointer.any_down()) {
            state.drag = None;
        }
    }

    /// The title's part of the head: only what isn't under the columns that stay.
    fn title_rect(&self, grid: &Grid, at: usize) -> Rect {
        let x = grid.x(at);
        let end = (x + grid.shown[at].width).min(grid.body.max.x);
        let start = if at < grid.stuck { x } else { x.max(grid.free) };
        Rect::from_min_max(
            pos2(start, grid.head.min.y),
            pos2(end.max(start), grid.head.max.y),
        )
    }

    /// The gap between two columns a dragged title is nearest to: the number of the column after.
    fn gap(&self, grid: &Grid, x: f32) -> usize {
        grid.columns_seen()
            .find(|c| x < grid.x(*c) + grid.shown[*c].width / 2.0)
            .unwrap_or(grid.shown.len())
    }

    /// The width that shows a column's title and its values in view whole.
    fn fitting<'c>(
        &self,
        painter: &Painter,
        grid: &Grid,
        index: usize,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
    ) -> f32 {
        let wide = |text: &str, font| {
            painter
                .layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER)
                .size()
                .x
        };
        let mut most = wide(&self.columns[index].title, theme::small_bold()) + 14.0;
        for row in grid.rows_seen() {
            let c = cell(row, index);
            let chip = c.chip.as_ref().map_or(0.0, |k| k.width(painter) + 6.0);
            let picture = c.picture.map_or(0.0, |_| ROW);
            most = most.max(wide(&c.text, face(&c)) + chip + picture);
        }
        (most + 2.0 * PAD + 1.0).min(super::columns::WIDEST)
    }

    /// The menu of one title.
    fn title_menu(
        &self,
        ui: &mut Ui,
        state: &mut TableState,
        at: usize,
        index: usize,
        answer: &mut Answer,
    ) {
        let column = &self.columns[index];
        if column.sorts {
            let (up, down) = match column.side {
                Side::Left => ("Sort A to Z", "Sort Z to A"),
                Side::Right => ("Sort Smallest to Largest", "Sort Largest to Smallest"),
            };
            for (words, down) in [(up, false), (down, true)] {
                if ui.button(words).clicked() {
                    state.sort = Some(Sort {
                        key: column.key.to_string(),
                        down,
                    });
                    answer.sorted = true;
                }
            }
            if state.sort.is_some() && ui.button("Clear Sort").clicked() {
                state.sort = None;
                answer.sorted = true;
            }
            ui.separator();
        }
        let stuck = state.columns.stuck_now();
        if stuck != at + 1 && ui.button("Freeze Up to This Column").clicked() {
            state.columns.stick(at + 1);
        }
        if stuck > 0 && ui.button("Unfreeze Columns").clicked() {
            state.columns.stick(0);
        }
        if ui.button("Hide Column").clicked() {
            state.columns.show(index, false);
        }
        if answer.sorted {
            ui.ctx().request_repaint();
        }
        ui.separator();
        menu::submenu(ui, "Columns", |ui| self.columns_menu(ui, state));
    }

    /// Which columns are shown.
    fn columns_menu(&self, ui: &mut Ui, state: &mut TableState) {
        egui::ScrollArea::vertical()
            .max_height(420.0)
            .show(ui, |ui| {
                for (index, mut shown) in state.columns.all().collect::<Vec<_>>() {
                    if tick(ui, &mut shown, &self.columns[index].title).changed() {
                        state.columns.show(index, shown);
                    }
                }
            });
        if state.columns.is_arranged(self.columns, self.stuck) {
            ui.separator();
            if ui.button("Reset Columns").clicked() {
                state.columns.put_back(self.columns, self.stuck);
                ui.close();
            }
        }
    }

    /// The pointer on the cells.
    fn pointer<'c>(
        &self,
        ui: &Ui,
        keys: Id,
        state: &mut TableState,
        grid: &Grid,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        answer: &mut Answer,
    ) {
        if self.rows == 0 || grid.shown.is_empty() {
            return;
        }
        let last = grid.shown.len() - 1;
        let down = answer.response.is_pointer_button_down_on();
        let press = Press::next(ui, keys, down, &mut state.waits);
        if let Some(press) = press {
            // A value half typed is taken first; one that isn't a value keeps its cell open.
            if state.open.is_some() {
                let mut taken = None;
                if !self.take(ui, keys, state, cell, None, &mut taken) {
                    return;
                }
                answer.edits = taken;
            }
            if grid.row_at(press.at.y).is_none() {
                return;
            }
            state.along_from = None;
            let (p, m) = (press.at, press.modifiers);
            let s = grid.nearest(p);
            let whole = p.x < grid.body.min.x + grid.gutter;
            let (from, to) = if whole {
                (Spot { column: 0, ..s }, Spot { column: last, ..s })
            } else {
                (s, s)
            };
            if press.second {
                if !state.picked.blocks().any(|b| b.has(s)) {
                    state.picked.put(s);
                    state.picked.set(from, to);
                }
                return;
            }
            let chosen = if m.shift {
                state.picked.stretch(to);
                true
            } else if m.command || m.ctrl {
                state.picked.toggle(from, to)
            } else {
                state.picked.put(from);
                state.picked.set(from, to);
                true
            };
            let drag = if whole { Drag::Rows } else { Drag::Cells };
            state.drag = chosen.then_some(drag);
        }
        let at = ui.input(|i| i.pointer.interact_pos());
        let response = &answer.response;
        if let (Some(drag @ (Drag::Cells | Drag::Rows)), Some(p), None) = (state.drag, at, press) {
            let mut to = grid.nearest(p);
            if drag == Drag::Rows {
                to.column = last;
            }
            if to != state.picked.head() {
                state.picked.stretch(to);
            }
            // Past the edge the rows come along, the faster the farther; the columns too, where
            // the block was begun in one that moves.
            let across = drag == Drag::Cells && state.picked.cursor.column >= grid.stuck;
            let went = [
                state.top.draw(ui, p.y, grid.body.y_range(), grid.tall()),
                across && state.left.draw(ui, p.x, grid.moving().x_range(), grid.wide),
            ];
            if went.contains(&true) {
                ui.ctx().request_repaint();
            }
        }
        if press::twice(response) {
            if let Some(p) = at.filter(|p| grid.row_at(p.y).is_some()) {
                if grid.column_at(p.x).is_some() {
                    self.open(ui, keys, state, cell, true, answer);
                }
            }
        }
    }

    /// The keyboard: what the table's keys do, and how the typing in an open cell ends.
    fn keys<'c>(
        &self,
        ui: &Ui,
        keys: Id,
        state: &mut TableState,
        grid: &Grid,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        answer: &mut Answer,
    ) -> Option<End> {
        if !ui.memory(|m| m.has_focus(keys)) {
            state.waiting.clear();
            // Left by the pointer or the window's own keys: the value is taken as with Enter.
            if state.open.as_ref().is_some_and(|o| o.why().is_none()) {
                self.take(ui, keys, state, cell, None, &mut answer.edits);
            }
            return None;
        }
        ui.memory_mut(|m| m.set_focus_lock_filter(keys, self.filter(state)));
        if state.open.is_none() && Popup::is_any_open(ui.ctx()) {
            // They are the menu's.
            return None;
        }
        if self.busy {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    let is = matches!(e, Event::Key { .. } | Event::Text(_) | Event::Paste(_));
                    if is {
                        state.waiting.push(e.clone());
                    }
                    !is
                });
            });
            return None;
        }
        if answer.edits.is_some() {
            // Taken by a press. What was typed after one on the table waits until the program has
            // the value; after one elsewhere it isn't the table's.
            if ui.rect_contains_pointer(grid.head.union(grid.body)) {
                let mut events = ui.input_mut(|i| std::mem::take(&mut i.events));
                state.waiting.append(&mut events);
            }
            return None;
        }
        let mut events = std::mem::take(&mut state.waiting);
        events.append(&mut ui.input_mut(|i| std::mem::take(&mut i.events)));
        let mut events = events.into_iter();
        let mut others = Vec::new();
        let mut ending = None;
        for event in events.by_ref() {
            if let Some(open) = &mut state.open {
                // A cell out of view comes back when it is typed in.
                if matches!(event, Event::Text(_) | Event::Key { pressed: true, .. }) {
                    state.reveal = Some(open.at);
                }
                if let Some(go) = Go::of(&event).filter(|_| self.offers.is_some()) {
                    if open.offered.are_new() || others.iter().any(offer::types) {
                        // What is offered is known when the text is: a frame later.
                        state.waiting.push(event);
                        break;
                    }
                    if open.offered.are_open() {
                        open.offered.go(go);
                        continue;
                    }
                }
                if asks_menu(&event) {
                    // Like a press elsewhere: the menu is of the row with the value in it.
                    if self.take(ui, keys, state, cell, None, &mut answer.edits) {
                        state.waiting.push(event);
                    }
                    break;
                }
                match end(&event, open.over) {
                    Some(e) => {
                        ending = Some(e);
                        break;
                    }
                    None => others.push(event),
                }
            } else {
                match act(&event, self.editable, self.grows.is_some()) {
                    Some(Act::Type) => {
                        if self.begin(ui, keys, state, cell) {
                            others.push(event);
                        }
                    }
                    Some(a) => {
                        self.act(ui, keys, state, grid, cell, a, answer);
                        if answer.edits.is_some() || answer.rows.is_some() {
                            break;
                        }
                    }
                    None => others.push(event),
                }
            }
        }
        // One act at a time: the program must have the values before the next one reads them.
        state.waiting.extend(events);
        ui.input_mut(|i| i.events = others);
        ending
    }

    /// Which keys lead out of the table: none that it has a use for.
    fn filter(&self, state: &TableState) -> egui::EventFilter {
        egui::EventFilter {
            tab: self.editable || state.open.is_some(),
            ..all_keys()
        }
    }

    /// One act of the keyboard, all cells closed.
    #[allow(clippy::too_many_arguments)]
    fn act<'c>(
        &self,
        ui: &Ui,
        keys: Id,
        state: &mut TableState,
        grid: &Grid,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        act: Act,
        answer: &mut Answer,
    ) {
        let (rows, columns) = (self.rows, grid.shown.len());
        if let Act::LetGo = act {
            let p = &mut state.picked;
            if p.more.is_empty() && p.block().is_one() {
                ui.memory_mut(|m| m.surrender_focus(keys));
            } else {
                p.put(p.cursor);
            }
            return;
        }
        if rows == 0 || columns == 0 {
            return;
        }
        if !matches!(act, Act::Along(_)) {
            state.along_from = None;
        }
        let go = |state: &mut TableState, by, grow| {
            if grow {
                let to = step(state.picked.head(), by, rows, columns);
                state.picked.stretch(to);
                state.reveal = Some(to);
            } else {
                let to = step(state.picked.cursor, by, rows, columns);
                state.picked.put(to);
                state.reveal = Some(to);
            }
        };
        // What is done to whole rows, where they are chosen from one end to the other.
        let whole = match act {
            Act::Empty | Act::Cut => self.takes_out && state.choose_named(),
            Act::Move(_) => self.grows.is_some(),
            _ => self.grows.is_some() && !state.whole_rows().is_empty(),
        };
        if whole {
            let runs = state.picked.rows().into_iter();
            let chosen = runs.flat_map(|(a, b)| a..=b).filter(|r| *r < self.own());
            let chosen: Vec<usize> = chosen.collect();
            let does: Option<fn(Vec<usize>) -> Rows> = match act {
                Act::Empty | Act::Cut => Some(Rows::Take),
                Act::Fill => Some(Rows::Again),
                Act::Move(true) => Some(|rows| Rows::Move(rows, true)),
                Act::Move(false) => Some(|rows| Rows::Move(rows, false)),
                _ => None,
            };
            if let Some(does) = does {
                if act == Act::Cut {
                    ui.ctx().copy_text(self.copied(state, cell, false));
                }
                answer.rows = (!chosen.is_empty()).then(|| does(chosen));
                return;
            }
        }
        let take = |how| Taking::new(how, self, &state.seen, cell);
        match act {
            Act::Go(by, grow) => go(state, by, grow),
            Act::Page(down, grow) => {
                go(state, Step::Rows(page(grid, down)), grow);
            }
            Act::Along(back) => {
                state.along_from.get_or_insert(state.picked.cursor.column);
                state.picked.after(false, back, rows, columns);
                state.reveal = Some(state.picked.cursor);
            }
            Act::All => {
                let end = Spot {
                    row: self.own().max(1) - 1,
                    column: columns - 1,
                };
                let c = state.picked.cursor;
                state.picked.set(Spot::default(), end);
                state.picked.more.clear();
                state.picked.cursor = c;
            }
            Act::WholeRows => {
                let b = state.picked.block();
                state.picked.set(
                    Spot {
                        column: 0,
                        ..b.first
                    },
                    Spot {
                        column: columns - 1,
                        ..b.last
                    },
                );
            }
            Act::WholeColumns => {
                let b = state.picked.block();
                state.picked.set(
                    Spot { row: 0, ..b.first },
                    Spot {
                        row: rows - 1,
                        ..b.last
                    },
                );
            }
            Act::Open(whole) => self.open(ui, keys, state, cell, whole, answer),
            Act::Empty => {
                let mut t = take(How::Emptied);
                each(&state.picked, |s| t.put(s, "", false));
                answer.edits = t.done();
            }
            Act::EmptyAndOpen => {
                self.begin(ui, keys, state, cell);
            }
            Act::Fill => {
                let mut t = take(How::Filled);
                for b in state.picked.blocks() {
                    // One row alone is filled from the row above it.
                    let from = if b.rows() == 1 {
                        match b.first.row.checked_sub(1) {
                            Some(above) => above,
                            None => continue,
                        }
                    } else {
                        b.first.row
                    };
                    for column in b.first.column..=b.last.column {
                        let source = cell(from, state.seen[column]);
                        for row in from + 1..=b.last.row {
                            t.put(Spot { row, column }, source.plain(), false);
                        }
                    }
                }
                answer.edits = t.done();
            }
            Act::Copy(titles) => ui.ctx().copy_text(self.copied(state, cell, titles)),
            Act::Cut => {
                ui.ctx().copy_text(self.copied(state, cell, false));
                let mut t = take(How::Emptied);
                each(&state.picked, |s| t.put(s, "", false));
                answer.edits = t.done();
            }
            Act::Paste(text) => {
                let mut t = take(How::Pasted);
                let rows = block::read(&text);
                let high = rows.len();
                let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
                if let Some(titles) = self.titled(&rows) {
                    let b = state.picked.block();
                    for (r, row) in (b.first.row..).zip(&rows[1..]) {
                        for (column, text) in titles.iter().zip(row) {
                            t.put_in(r, *column, text, true);
                        }
                    }
                    let last = b.first.row + high - 2;
                    answer.edits = t.done();
                    // A column that is given something is there to be seen.
                    let edits = answer.edits.iter().flat_map(|e| &e.cells);
                    for e in edits.filter(|e| !e.text.is_empty()) {
                        state.columns.show(e.column, true);
                    }
                    state.choose_rows(b.first.row, last);
                    return;
                }
                if high * wide == 1 {
                    // One value goes into every chosen cell.
                    each(&state.picked, |s| t.put(s, &rows[0][0], true));
                } else if high * wide > 1 {
                    let b = state.picked.block();
                    // A block that fits a whole number of times into the chosen one fills it.
                    let (down, across) =
                        if b.rows().is_multiple_of(high) && b.columns().is_multiple_of(wide) {
                            (b.rows(), b.columns())
                        } else {
                            (high, wide)
                        };
                    for r in 0..down {
                        for c in 0..across {
                            // A row may have fewer values than another.
                            let Some(text) = rows[r % high].get(c % wide) else {
                                continue;
                            };
                            let at = Spot {
                                row: b.first.row + r,
                                column: b.first.column + c,
                            };
                            t.put(at, text, true);
                        }
                    }
                    let last = match self.grows {
                        Some(_) => usize::MAX,
                        None => self.rows - 1,
                    };
                    let to = Spot {
                        row: (b.first.row + down - 1).min(last),
                        column: (b.first.column + across - 1).min(columns - 1),
                    };
                    let done = t.done();
                    state.picked.put(b.first);
                    state.picked.set(b.first, to);
                    answer.edits = done;
                    return;
                }
                answer.edits = t.done();
            }
            Act::Type | Act::LetGo | Act::Move(_) => {}
        }
    }

    /// The columns the first row of a copied block names, by their places among the table's own,
    /// when all of it are titles.
    fn titled(&self, block: &[Vec<String>]) -> Option<Vec<usize>> {
        let [titles, _, ..] = block else { return None };
        let of = |title: &String| {
            let mut all = self.columns.iter();
            all.position(|c| c.title.eq_ignore_ascii_case(title))
        };
        titles.iter().map(of).collect()
    }

    /// The chosen cells as text: every row and column with a chosen cell, and nothing where a
    /// cell between them isn't chosen.
    fn copied<'c>(
        &self,
        state: &TableState,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        titles: bool,
    ) -> String {
        let columns = state.picked.columns();
        let columns = || columns.iter().flat_map(|(a, b)| *a..=*b);
        let blocks: Vec<Block> = state.picked.blocks().collect();
        let mut out = block::Writer::default();
        if titles {
            for c in columns() {
                out.cell(&self.columns[state.seen[c]].title);
            }
            out.end_row();
        }
        for (first, last) in state.picked.rows() {
            for row in (first..=last).filter(|r| *r < self.own()) {
                for column in columns() {
                    if blocks.iter().any(|b| b.has(Spot { row, column })) {
                        out.cell(cell(row, state.seen[column]).plain());
                    } else {
                        out.cell("");
                    }
                }
                out.end_row();
            }
        }
        out.finish()
    }

    /// Opens the cursor's cell with what it holds, or the row where it can't be typed into.
    fn open<'c>(
        &self,
        ui: &Ui,
        keys: Id,
        state: &mut TableState,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        whole: bool,
        answer: &mut Answer,
    ) {
        let at = state.picked.cursor;
        let held = cell(at.row, state.seen[at.column]);
        if !self.editable || held.locked {
            answer.opened = Some(at.row);
            return;
        }
        let before = held.plain().to_owned();
        state.open = Some(Open::new(ui.ctx(), keys, at, before, false, whole));
        state.reveal = Some(at);
    }

    /// Opens the cursor's cell for typing that takes its place. Says whether it can be.
    fn begin<'c>(
        &self,
        ui: &Ui,
        keys: Id,
        state: &mut TableState,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
    ) -> bool {
        if self.rows == 0 || state.seen.is_empty() {
            return false;
        }
        let at = state.picked.cursor;
        let held = cell(at.row, state.seen[at.column]);
        if held.locked {
            return false;
        }
        let before = held.plain().to_owned();
        state.open = Some(Open::new(ui.ctx(), keys, at, before, true, false));
        state.reveal = Some(at);
        true
    }

    /// Takes the open cell's value, into it or into every chosen cell, and closes it: `ending` is
    /// what the person said of it, when they didn't just go elsewhere. One that isn't a value for
    /// the cell leaves it open, and says why.
    fn take<'c>(
        &self,
        ui: &Ui,
        keys: Id,
        state: &mut TableState,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        ending: Option<End>,
        edits: &mut Option<Edits>,
    ) -> bool {
        let Some(open) = &mut state.open else {
            return true;
        };
        let typed = open.text != open.before;
        if let Some(offer) = open.offered.chosen(typed, ending.is_some()) {
            open.text = offer.typed().to_owned();
        }
        let text = open.text.trim().to_owned();
        let mut t = Taking::new(How::Typed, self, &state.seen, cell);
        // One that was only opened has its spaces still.
        if open.text != open.before && text != open.before {
            t.put(open.at, &text, true);
        }
        if let Some(r) = t.edits.refused.pop() {
            open.refused = Some((open.text.clone(), r.why));
            open.choose(ui.ctx(), keys, true);
            state.reveal = Some(open.at);
            state.waiting.clear();
            return false;
        }
        if ending == Some(End::Everywhere) {
            let at = open.at;
            each(&state.picked, |s| {
                if s != at {
                    t.put(s, &text, false);
                }
            });
        }
        *edits = t.done();
        state.open = None;
        ui.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(keys));
        true
    }

    /// The typing is over: the value is taken or let go of, and the cursor goes on.
    #[allow(clippy::too_many_arguments)]
    fn close<'c>(
        &self,
        ui: &Ui,
        keys: Id,
        state: &mut TableState,
        grid: &Grid,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        ending: End,
        answer: &mut Answer,
    ) {
        let (rows, columns) = (self.rows, grid.shown.len());
        if ending == End::LetGo {
            state.open = None;
            ui.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(keys));
            ui.ctx().request_repaint();
            return;
        }
        if !self.take(ui, keys, state, cell, Some(ending), &mut answer.edits) {
            ui.ctx().request_repaint();
            return;
        }
        // After a new row there is another to come.
        let own = self.own();
        let new = |e: &Edits| e.cells.iter().any(|c| c.row >= own);
        let rows = rows + usize::from(answer.edits.as_ref().is_some_and(new));
        match ending {
            End::Next { down: false, back } => {
                state.along_from.get_or_insert(state.picked.cursor.column);
                state.picked.after(false, back, rows, columns);
            }
            End::Next { down: true, back } => {
                // After a row was typed along with Tab, the next one begins where it did.
                if let Some(column) = state.along_from.take() {
                    if state.picked.block().is_one() {
                        let row = state.picked.cursor.row;
                        state.picked.put(Spot { row, column });
                    }
                }
                state.picked.after(true, back, rows, columns);
            }
            End::Step(by) => {
                let to = step(state.picked.cursor, by, rows, columns);
                state.picked.put(to);
            }
            End::Page(down) => {
                let by = Step::Rows(page(grid, down));
                let to = step(state.picked.cursor, by, rows, columns);
                state.picked.put(to);
            }
            End::Everywhere | End::Here | End::LetGo => {}
        }
        if !matches!(ending, End::Next { down: false, .. } | End::Here) {
            state.along_from = None;
        }
        state.reveal = Some(state.picked.cursor);
        ui.ctx().request_repaint();
    }

    /// The field in the open cell's place, and what is offered under it. Answers whether one of
    /// the offers was clicked.
    fn open_cell(
        &self,
        ui: &mut Ui,
        keys: Id,
        state: &mut TableState,
        grid: &Grid,
        focused: bool,
    ) -> bool {
        let look = Look::of(ui);
        let Some(open) = &mut state.open else {
            return false;
        };
        let column = &self.columns[grid.shown[open.at.column].index];
        let clip = grid.clip(open.at.column);
        let mut rect = grid.cell(open.at);
        // A long value takes the room of the cells beside it.
        let text = ui
            .painter()
            .layout_no_wrap(open.text.clone(), theme::text(), look.text);
        let wanted = (text.size().x + 2.0 * PAD + 10.0).max(rect.width());
        match column.side {
            Side::Left => rect.max.x = (rect.min.x + wanted).min(clip.max.x.max(rect.max.x)),
            Side::Right => rect.min.x = (rect.max.x - wanted).max(clip.min.x.min(rect.min.x)),
        }
        let mut child = ui.new_child(UiBuilder::new().id_salt("open").max_rect(rect));
        child.set_clip_rect(clip.intersect(ui.clip_rect()));
        let wrong = open.why().is_some();
        let frame = if wrong {
            look.ask.ink
        } else if focused {
            look.accent
        } else {
            look.edge
        };
        child
            .painter()
            .rect_filled(rect, CornerRadius::ZERO, look.paper);
        child.painter().rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(2.0, frame),
            StrokeKind::Inside,
        );
        let align = match column.side {
            Side::Left => Align::Min,
            Side::Right => Align::Max,
        };
        let field = text::field(&mut child, keys, &mut open.text, false, None, |f| {
            f.font(theme::text())
                .text_color(look.text)
                .frame(Frame::new().inner_margin(Margin {
                    left: 7,
                    right: 7,
                    top: 0,
                    bottom: 0,
                }))
                .min_size(rect.size())
                .desired_width(rect.width())
                .horizontal_align(align)
                .event_filter(all_keys())
        });
        // A cell is open only until what is in it is taken.
        text::types(ui.ctx(), keys);
        // What the field read is read: no shortcut of the program sees it as well.
        if focused {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        Event::Text(_)
                            | Event::Copy
                            | Event::Cut
                            | Event::Paste(_)
                            | Event::Ime(_)
                            | Event::Key {
                                key: egui::Key::Z
                                    | egui::Key::Y
                                    | egui::Key::A
                                    | egui::Key::Backspace
                                    | egui::Key::Delete
                                    | egui::Key::Home
                                    | egui::Key::End
                                    | egui::Key::ArrowLeft
                                    | egui::Key::ArrowRight,
                                ..
                            }
                    )
                });
            });
        }
        // A press in the field makes it one that was opened: its arrows walk in the text.
        if field.response.response.is_pointer_button_down_on() {
            open.over = false;
        }
        let mut clicked = false;
        if let Some(offers) = self.offers {
            if !open.offered.are_of(&open.text) {
                let all = open.offered.are_new() && !open.over;
                let typed = if all { "" } else { &open.text };
                let column = grid.shown[open.at.column].index;
                let list = offers(open.at.row, column, typed);
                let offered = &mut open.offered;
                offered.open(ui.painter(), &open.text, typed, &open.text, list);
                let text = open.text.trim();
                let is_none = |c: super::Check<'_>| c(open.at.row, column, text).is_err();
                let new = !text.is_empty() && open.text != open.before;
                if new && self.check.is_some_and(is_none) {
                    offered.choose_first();
                }
            }
            let line = rect.intersect(clip);
            if !focused {
                open.offered.close();
            } else if line.is_positive() {
                let why = open.why().map(str::to_owned);
                // Under the cell, not under its text: they stay where they are while that grows.
                let own = grid.cell(open.at).intersect(clip);
                let (from, least) = (own.min.x, own.width());
                clicked = open
                    .offered
                    .show(ui, keys, line, (from, least), why.as_deref(), None);
            }
        }
        if let Some(why) = open.why().filter(|_| !open.offered.are_open()) {
            why_not(&child, look, rect, clip, why);
        }
        clicked
    }

    /// What there is to say about the cell under the pointer.
    fn hints<'c>(
        &self,
        ui: &Ui,
        id: Id,
        grid: &Grid,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        response: &Response,
    ) {
        let Some(p) = response.hover_pos() else {
            return;
        };
        let (Some(row), Some(column)) = (grid.row_at(p.y), grid.column_at(p.x)) else {
            return;
        };
        let at = Spot { row, column };
        let c = cell(row, grid.shown[column].index);
        let rect = grid.cell(at).intersect(grid.clip(column));
        let cut = {
            let chip = c.chip.as_ref().map_or(0.0, |k| k.width(ui.painter()) + 6.0);
            let room = grid.shown[column].width - 2.0 * PAD - chip;
            let ink = egui::Color32::PLACEHOLDER;
            one_line(ui.painter(), &c.text, face(&c), ink, room).elided
        };
        if !cut && c.note.is_none() && c.wrong.is_none() {
            return;
        }
        let hint = ui.interact(rect, id.with(("hint", row, column)), Sense::hover());
        hint.on_hover_ui_at_pointer(|ui| {
            let look = Look::of(ui);
            if cut {
                ui.label(&*c.text);
            }
            if let Some(note) = &c.note {
                ui.label(egui::RichText::new(&**note).color(look.weak));
            }
            if let Some(why) = &c.wrong {
                ui.label(egui::RichText::new(&**why).color(look.ask.ink));
            }
        });
    }
}

/// Whether `event` asks for the menu of what the cursor is on.
fn asks_menu(event: &Event) -> bool {
    let Event::Key {
        key: egui::Key::F10,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    modifiers.shift_only()
}

/// Calls `f` for every chosen cell, and once for each.
fn each(picked: &Picked, mut f: impl FnMut(Spot)) {
    for b in picked.apart() {
        for row in b.first.row..=b.last.row {
            for column in b.first.column..=b.last.column {
                f(Spot { row, column });
            }
        }
    }
}

/// The type a cell's text is in: bold when it stands out, or is new or changed here.
fn face(c: &Cell<'_>) -> FontId {
    if c.bold || matches!(c.mark, Some(Mark::New | Mark::Changed)) {
        theme::bold()
    } else {
        theme::text()
    }
}

/// A view's height in rows, down or up, one of them kept in view.
fn page(grid: &Grid, down: bool) -> isize {
    let rows = whole(grid.high() / f64::from(ROW)).saturating_sub(1).max(1);
    let rows = isize::try_from(rows).unwrap_or(isize::MAX);
    if down {
        rows
    } else {
        -rows
    }
}

/// Why a value can't be taken, under its cell, or over it at the table's end.
fn why_not(ui: &Ui, look: &Look, cell: Rect, clip: Rect, why: &str) {
    let words = ui.painter().layout(
        why.to_owned(),
        theme::small(),
        look.ask.ink,
        (clip.width() - 24.0).clamp(80.0, 320.0),
    );
    let size = words.size() + vec2(2.0 * PAD + 14.0, 8.0);
    let below = cell.max.y + 2.0 + size.y <= clip.max.y;
    let y = if below {
        cell.max.y + 2.0
    } else {
        cell.min.y - 2.0 - size.y
    };
    let x = cell.min.x.min(clip.max.x - size.x).max(clip.min.x);
    let rect = Rect::from_min_size(pos2(x, y), size);
    let told = ui.interact(rect, ui.id().with("why not"), Sense::hover());
    told.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, why));
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::ROUND),
        look.ask.wash,
        Stroke::new(1.0, look.ask.ink),
        StrokeKind::Inside,
    );
    Icon::Ask.paint(
        ui.painter(),
        pos2(
            rect.min.x + PAD + 3.0,
            rect.min.y + 4.0 + words.rows[0].height() / 2.0,
        ),
        11.0,
        look.ask.ink,
    );
    ui.painter()
        .galley(rect.min + vec2(PAD + 14.0, 4.0), words, look.ask.ink);
}

impl Table<'_> {
    /// Draws the cells in view, and only those.
    fn paint<'c>(
        &self,
        ui: &Ui,
        id: Id,
        state: &TableState,
        grid: &Grid,
        cell: &dyn Fn(usize, usize) -> Cell<'c>,
        focused: bool,
    ) {
        let look = Look::of(ui);
        let all = Rect::from_min_max(grid.head.min, pos2(grid.head.max.x, grid.body.max.y));
        let painter = ui.painter_at(all);
        let rows = grid.rows_seen();
        let seen: Vec<usize> = grid.columns_seen().collect();
        let body = painter.with_clip_rect(grid.body);
        let end = grid.x(grid.shown.len()).min(grid.body.max.x);

        // The rows' grounds.
        let over = ui.input(|i| i.pointer.hover_pos()).filter(|p| {
            state.drag.is_none() && grid.body.contains(*p) && ui.rect_contains_pointer(grid.body)
        });
        let over = over.and_then(|p| grid.row_at(p.y));
        let mut marks: Vec<(usize, Mark)> = Vec::new();
        for row in rows.clone() {
            let is_own = row < self.own();
            let mark = self.marks.filter(|_| is_own).and_then(|m| m(row));
            let ground = if over == Some(row) {
                Some(look.hover)
            } else if is_own && self.washed.is_some_and(|w| w(row)) {
                let tone = look.tone(mark.unwrap_or(Mark::Changed));
                Some(tone.wash.gamma_multiply(0.55))
            } else {
                None
            };
            let (y, below) = (grid.y(row), grid.y(row + 1));
            if let Some(ground) = ground {
                body.rect_filled(
                    Rect::from_min_max(pos2(grid.body.min.x, y), pos2(end, below)),
                    CornerRadius::ZERO,
                    ground,
                );
            }
            marks.extend(mark.map(|m| (row, m)));
        }
        // What is chosen, by block and by the parts of the table that move apart.
        let one = state.picked.more.is_empty() && state.picked.block().is_one();
        if !one {
            for b in state.picked.blocks() {
                for (part, columns) in [
                    (grid.moving(), grid.stuck..grid.shown.len()),
                    (grid.staying(), 0..grid.stuck),
                ] {
                    let first = b.first.column.max(columns.start);
                    let last = (b.last.column + 1).min(columns.end);
                    let (top, under) =
                        (b.first.row.max(rows.start), (b.last.row + 1).min(rows.end));
                    if first >= last || top >= under {
                        continue;
                    }
                    let last = last - 1;
                    let r = Rect::from_min_max(
                        pos2(grid.x(first), grid.y(top)),
                        pos2(grid.x(last) + grid.shown[last].width, grid.y(under)),
                    );
                    body.rect_filled(r.intersect(part), CornerRadius::ZERO, look.select);
                }
            }
        }
        // The lines, whole pixels all.
        let px = 1.0 / ui.pixels_per_point();
        for row in rows.clone() {
            let y = grid.y(row + 1);
            body.rect_filled(
                Rect::from_min_max(pos2(grid.body.min.x, y - px), pos2(end, y)),
                CornerRadius::ZERO,
                look.line,
            );
        }

        let mut parts = Parts::of(ui, id, |n| n.set_role(Role::Table));
        for (part, still) in [(grid.moving(), false), (grid.staying(), true)] {
            if part.width() <= 0.0 {
                continue;
            }
            let painter = painter.with_clip_rect(part);
            let bottom = grid.y(rows.end).min(grid.body.max.y);
            for &column in seen.iter().filter(|c| (**c < grid.stuck) == still) {
                let shown = grid.shown[column];
                let side = self.columns[shown.index].side;
                if self.editable {
                    let x = grid.x(column) + shown.width;
                    painter.rect_filled(
                        Rect::from_min_max(pos2(x - px, grid.body.min.y), pos2(x, bottom)),
                        CornerRadius::ZERO,
                        look.line,
                    );
                }
                for row in rows.clone() {
                    let at = Spot { row, column };
                    let c = cell(row, shown.index);
                    let rect = grid.cell(at);
                    draw(&painter, look, rect, &c, side);
                    let own = id.with(("cell", row, column));
                    parts.tell(own, rect.intersect(part), |n| {
                        n.set_role(Role::Cell);
                        match self.grows.filter(|_| row >= self.own() && column == 0) {
                            Some(hint) => n.set_label(hint),
                            None => n.set_label(c.text.to_string()),
                        }
                        let title = &self.columns[shown.index].title;
                        n.set_description(format!("{title}, row {}", row + 1));
                    });
                }
            }
        }
        parts.done();
        // The rows' marks, and the edge of what stays in view.
        for (row, mark) in marks {
            let at = pos2(
                grid.body.min.x + grid.gutter / 2.0,
                (grid.y(row) + grid.y(row + 1)) / 2.0,
            );
            Icon::of(mark).paint(&body, at, 12.0, look.tone(mark).ink);
        }
        if let Some(hint) = self.grows.filter(|_| rows.contains(&self.own())) {
            // The row that isn't there yet, while nothing is typed in it.
            let row = self.own();
            let open = state.open.as_ref().is_some_and(|o| o.at.row == row);
            let middle = (grid.y(row) + grid.y(row + 1)) / 2.0;
            let sign = pos2(grid.body.min.x + grid.gutter / 2.0, middle);
            if grid.gutter > 0.0 {
                Icon::Plus.paint(&body, sign, 10.0, look.faint);
            }
            if !open && !grid.shown.is_empty() {
                let from = grid.x(0) + PAD;
                let room = grid.body.max.x - from;
                let words = one_line(&body, hint, theme::text(), look.faint, room);
                body.galley(pos2(from, middle - words.size().y / 2.0), words, look.faint);
            }
        }
        if grid.stuck > 0 {
            let x = grid.free;
            painter.rect_filled(
                Rect::from_min_max(pos2(x - px, grid.head.min.y), pos2(x, grid.body.max.y)),
                CornerRadius::ZERO,
                look.edge,
            );
        }
        if self.rows == 0 {
            let words = painter.layout_no_wrap(self.empty.to_owned(), theme::text(), look.weak);
            let room = Rect::from_min_size(grid.body.min, vec2(grid.body.width(), 5.0 * ROW));
            let at = Align2::CENTER_CENTER.align_size_within_rect(words.size(), room);
            painter.galley(at.min, words, look.weak);
        } else if !grid.shown.is_empty() {
            // The cell typing goes into.
            let c = state.picked.cursor;
            let part = grid.clip(c.column);
            let painter = painter.with_clip_rect(part);
            let rect = grid.cell(c);
            let color = if focused { look.accent } else { look.faint };
            if state.open.is_none() {
                painter.rect_stroke(
                    rect,
                    CornerRadius::ZERO,
                    Stroke::new(if focused { 2.0 } else { 1.0 }, color),
                    StrokeKind::Inside,
                );
            }
        }
        self.paint_titles(ui, state, grid, &seen);
    }

    /// Draws the titles, over the cells.
    fn paint_titles(&self, ui: &Ui, state: &TableState, grid: &Grid, seen: &[usize]) {
        let look = Look::of(ui);
        let painter = ui.painter_at(grid.head);
        let px = 1.0 / ui.pixels_per_point();
        painter.rect_filled(grid.head, CornerRadius::ZERO, look.header);
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| grid.head.contains(*p) && ui.rect_contains_pointer(grid.head));
        for &at in seen {
            let shown = grid.shown[at];
            let column = &self.columns[shown.index];
            let rect = self.title_rect(grid, at);
            let painter = painter.with_clip_rect(rect);
            let whole =
                Rect::from_min_size(pos2(grid.x(at), grid.head.min.y), vec2(shown.width, HEAD));
            let sorted = state.sort.as_ref().filter(|s| s.key == column.key);
            let held = state.drag == Some(Drag::Title(at));
            let over = pointer.is_some_and(|p| rect.contains(p)) || held;
            if over && column.sorts {
                painter.rect_filled(rect, CornerRadius::ZERO, look.hover);
            }
            let ink = if sorted.is_some() || over {
                look.text
            } else {
                look.weak
            };
            let arrow = if sorted.is_some() { 14.0 } else { 0.0 };
            let words = one_line(
                &painter,
                &column.title,
                theme::small_bold(),
                ink,
                shown.width - 2.0 * PAD - arrow,
            );
            let inner = whole.shrink2(vec2(PAD, 0.0));
            let (text, arrow_at) = match column.side {
                Side::Left => {
                    let t = Align2::LEFT_CENTER.align_size_within_rect(words.size(), inner);
                    (t, t.max.x + 8.0)
                }
                Side::Right => {
                    let room = Rect::from_min_max(inner.min, pos2(inner.max.x, inner.max.y));
                    let t = Align2::RIGHT_CENTER.align_size_within_rect(words.size(), room);
                    (t, t.min.x - 8.0)
                }
            };
            painter.galley(text.min, words, ink);
            if let Some(s) = sorted {
                let icon = if s.down { Icon::Down } else { Icon::Up };
                icon.paint(
                    &painter,
                    pos2(arrow_at, whole.center().y),
                    11.0,
                    look.accent,
                );
            }
            // Where a width is taken hold of.
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(whole.max.x - px, whole.min.y + 6.0),
                    pos2(whole.max.x, whole.max.y - 6.0),
                ),
                CornerRadius::ZERO,
                look.edge,
            );
        }
        if let (Some(Drag::Title(_)), Some(p)) =
            (state.drag, ui.input(|i| i.pointer.interact_pos()))
        {
            // Where the title would come to stand.
            let x = grid.x(self.gap(grid, p.x)).max(grid.body.min.x + 1.0);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(x - 1.0, grid.head.min.y),
                    pos2(x + 1.0, grid.head.max.y),
                ),
                CornerRadius::ZERO,
                look.accent,
            );
            ui.set_cursor_icon(CursorIcon::Grabbing);
        }
        // The button of the columns' menu, on a ground of its own over the last title.
        let corner = Rect::from_min_max(pos2(grid.body.max.x, grid.head.min.y), grid.head.max);
        let more = pointer.is_some_and(|p| corner.contains(p));
        painter.rect_filled(
            corner,
            CornerRadius::ZERO,
            if more { look.hover } else { look.header },
        );
        painter.rect_filled(
            Rect::from_min_size(corner.min, vec2(px, corner.height())),
            CornerRadius::ZERO,
            look.edge,
        );
        Icon::Down.paint(
            &painter,
            corner.center(),
            10.0,
            if more { look.text } else { look.weak },
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(grid.head.min.x, grid.head.max.y - px), grid.head.max),
            CornerRadius::ZERO,
            look.edge,
        );
    }
}

/// One cell: its bar, its text, its chip.
fn draw(painter: &Painter, look: &Look, rect: Rect, c: &Cell<'_>, side: Side) {
    let ink = match c.mark {
        Some(Mark::Gone | Mark::Later) => look.weak,
        _ if c.wrong.is_some() => look.ask.ink,
        _ if c.weak => look.weak,
        _ => look.text,
    };
    if let Some(mark) = c.mark {
        let tone = look.tone(mark);
        let bar = Rect::from_min_max(
            pos2(rect.min.x, rect.min.y + 2.0),
            pos2(rect.min.x + 3.0, rect.max.y - 3.0),
        );
        if mark == Mark::Later {
            // What isn't there yet has a broken bar.
            let third = bar.height() / 3.0;
            for y in [bar.min.y, bar.max.y - third] {
                painter.rect_filled(
                    Rect::from_min_size(pos2(bar.min.x, y), vec2(3.0, third)),
                    CornerRadius::ZERO,
                    tone.ink,
                );
            }
        } else {
            painter.rect_filled(bar, CornerRadius::ZERO, tone.ink);
        }
    }
    let mut room = rect.shrink2(vec2(PAD, 0.0));
    if let Some(picture) = c.picture {
        let side = rect.height() - 3.0;
        let at = pos2(rect.min.x + 4.0, rect.center().y - side / 2.0);
        picture.paint(painter, Rect::from_min_size(at, Vec2::splat(side)));
        room.min.x = (at.x + side + 6.0).min(room.max.x);
    }
    if let Some(chip) = &c.chip {
        let width = chip.width(painter).min(room.width());
        let at = if c.text.is_empty() && side == Side::Left {
            room
        } else {
            Rect::from_min_max(pos2(room.max.x - width, room.min.y), room.max)
        };
        chip.paint(painter, look, at, false);
        room.max.x -= width + 6.0;
    }
    if c.text.is_empty() || room.width() < 4.0 {
        return;
    }
    let words = one_line(painter, &c.text, face(c), ink, room.width());
    let align = match side {
        Side::Left => Align2::LEFT_CENTER,
        Side::Right => Align2::RIGHT_CENTER,
    };
    let at = align.align_size_within_rect(words.size(), room);
    let (from, to, middle) = (at.min.x, at.max.x, at.center().y);
    painter.galley(at.min, words, ink);
    if c.mark == Some(Mark::Gone) {
        painter.hline(from..=to, middle + 0.5, Stroke::new(1.0, look.gone.ink));
    }
    if c.wrong.is_some() {
        painter.hline(from..=to, at.max.y - 1.0, Stroke::new(1.5, look.ask.ink));
    }
}
