//! How an outline is drawn.

use egui::accesskit::Role;
use egui::emath::GuiRounding as _;
use egui::style::ScrollAnimation;
use egui::{
    pos2, vec2, CornerRadius, CursorIcon, Event, EventFilter, Id, Key, Modifiers, Painter, Rect,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, WidgetType,
};

use super::lay::{Places, ABOVE, AROUND, BACK, IN, UNDER, WAY};
use super::{row, Ask, Gap, Outline, OutlineAnswer, OutlineState};
use crate::icon::Icon;
use crate::menu;
use crate::offer;
use crate::parts::Parts;
use crate::press;
use crate::question::Question;
use crate::text::{self, one_line, FIND};
use crate::theme::{self, Look, Mark, PAD, ROW};

/// How wide the parts of a line get.
const WIDE: f32 = 760.0;

/// How a line is drawn.
#[derive(Clone, Copy)]
struct How {
    /// It is chosen, and the outline is where the person is.
    lit: bool,
    /// The keyboard is on it.
    active: bool,
    over: bool,
    /// Its parts are shown below it.
    open: bool,
    /// The keys ask where it leads.
    forks: bool,
}

impl Outline<'_> {
    /// Draws the lines in all the width there is, as high as they need, and answers what was done
    /// with them. `parts` draws what there is to say of the line that is open; it is told whether
    /// the keyboard comes to that now.
    pub fn show(
        self,
        ui: &mut Ui,
        state: &mut OutlineState,
        parts: impl FnOnce(&mut Ui, usize, bool),
    ) -> OutlineAnswer {
        let id = ui.make_persistent_id(self.id);
        let width = ui.available_width();
        self.measure(ui.painter(), &mut state.laid, width);
        state.picked.keep(self.lines.len(), 1);
        let was = state.cursor();
        let above = |n: usize| self.above(n);
        let laid = std::mem::take(&mut state.laid.tops);
        let from = ui.cursor().min;
        let place = |state: &OutlineState| Places {
            from,
            width,
            laid: &laid,
            above: &above,
            open: self.opened(state).map(|n| (n, state.parts)),
            boxed: self.boxed(state),
        };
        let before = place(state);
        let high = before.top(self.lines.len()) - from.y + self.rest(state);
        let rect = Rect::from_min_size(from, vec2(width, high));

        let had = ui.memory(|m| m.has_focus(id));
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let pressed = self.pointer(ui, state, &before, &response);
        let typed = self.keys(ui, id, state, pressed.is_some());
        let mut ask = pressed.or(typed);
        press::keep(ui, id, rect, had);
        let active = ui.memory(|m| m.has_focus(id));
        if active {
            if !had && !ui.input(|i| i.pointer.any_pressed()) {
                // Whoever comes with the keyboard sees where they are.
                state.reveal = true;
            }
            let keys = EventFilter {
                vertical_arrows: true,
                escape: state.open.is_some(),
                ..EventFilter::default()
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, keys));
        }

        // What is below a change of this frame is drawn where it is now.
        let mut now = place(state);
        let stays = self.stays(ui, state.cursor(), &before, &now);
        let over = ui.input(|i| i.pointer.hover_pos());
        let over = over.filter(|p| response.contains_pointer() && rect.contains(*p));
        let over = over.and_then(|p| now.at(p.y));
        let clip = ui.clip_rect();
        let mut told = Parts::of(ui, id, |n| n.set_role(Role::Tree));
        let painter = ui
            .painter()
            .with_clip_rect(clip.intersect(rect.expand(1.0)));
        let mut parts = Some(parts);
        let lit = active || state.open.is_some() || state.among;
        let mut cut = None;
        if now.boxed.is_some_and(|b| b.0 == 0) {
            ask = ask.or(self.add_box(ui, id, state, from.y, width));
            now.boxed = self.boxed(state).filter(|b| b.0 == 0);
        }
        let forks = state.forks.take();
        for (n, line) in self.lines.iter().enumerate() {
            let r = now.line(n);
            if r.max.y >= clip.min.y && r.min.y <= clip.max.y {
                let how = How {
                    lit: lit && state.picked.blocks().any(|b| b.has(row(n))),
                    active: active && n == state.cursor(),
                    over: over == Some(n),
                    open: now.open.is_some_and(|o| o.0 == n),
                    forks: forks == Some(n),
                };
                if how.active {
                    menu::stands_at(ui.ctx(), id, r);
                }
                let (is_cut, did) = self.draw(ui, id, &painter, state.laid.labels, r, n, how);
                ask = ask.or(did);
                if is_cut && how.over && !how.open {
                    cut = Some(line);
                }
                let level = if self.heads.is_some() && !line.head {
                    2
                } else {
                    1
                };
                told.tell(id.with(("line", n)), r.intersect(clip), |node| {
                    node.set_role(Role::TreeItem);
                    node.set_level(level);
                    node.set_label(line.name());
                    node.set_selected(how.lit);
                    if line.opens() {
                        node.set_expanded(how.open);
                    }
                    let mark = line.mark.map_or("", Mark::words);
                    let said = [&*line.more, &*line.note, mark];
                    let said: Vec<&str> = said.into_iter().filter(|s| !s.is_empty()).collect();
                    if !said.is_empty() {
                        node.set_value(said.join(", "));
                    }
                });
            }
            if let Some(parts) = parts.take_if(|_| now.open.is_some_and(|o| o.0 == n)) {
                let high = self.parts(ui, id, state, r.max.y, width, n, parts);
                now.open = Some((n, high));
            }
            if now.boxed.is_some_and(|b| b.0 == n + 1) {
                ask = ask.or(self.add_box(ui, id, state, now.end(n), width));
                now.boxed = self.boxed(state).filter(|b| b.0 == n + 1);
            }
        }
        told.done();
        let end = now.top(self.lines.len());
        if self.is_empty(state) {
            let look = Look::of(ui);
            let words = one_line(&painter, self.empty, theme::text(), look.weak, width - IN);
            painter.galley(pos2(from.x + IN, end + 3.0), words, look.weak);
        }
        self.ends(ui, id, state, &now, end);
        if !stays && std::mem::take(&mut state.reveal) && !self.lines.is_empty() {
            let n = state.cursor();
            let mut place = now.line(n);
            let boxed = now.boxed.filter(|b| b.0 == n + 1).map_or(0.0, |b| b.1);
            place.max.y = now.end(n) + boxed;
            ui.scroll_to_rect(place, None);
        }
        if let Some(line) = cut {
            response.clone().on_hover_ui_at_pointer(|ui| {
                ui.label(line.name());
                if !line.more.is_empty() {
                    ui.weak(&*line.more);
                }
            });
        }
        let real = Rect::from_min_max(from, pos2(from.x + width, end + self.rest(state)));
        ui.advance_cursor_after_rect(real);
        if (real.height() - high).abs() > 0.5 {
            // The pointer finds things where they were drawn.
            ui.ctx().request_repaint();
        }
        state.laid.tops = laid;
        OutlineAnswer {
            moved: state.cursor() != was,
            response,
            ask,
        }
    }

    /// Keeps the line `n`, which the cursor is on, where it is on the screen when what is above it
    /// opens or closes. Answers whether it has to be: then nothing of this pass is seen.
    fn stays(&self, ui: &Ui, n: usize, before: &Places<'_>, now: &Places<'_>) -> bool {
        let open = |p: &Places<'_>| p.open.map(|o| o.0);
        if n >= self.lines.len() || open(before) == open(now) {
            return false;
        }
        let (was, is) = (before.line(n), now.line(n));
        let by = was.min.y - is.min.y;
        if by.abs() < 0.5 || !ui.clip_rect().intersects(was) {
            return false;
        }
        ui.scroll_with_delta_animation(vec2(0.0, by), ScrollAnimation::none());
        ui.ctx()
            .request_discard("the line a person is on stays where it is");
        if !ui.ctx().will_discard() {
            ui.ctx().request_repaint();
        }
        true
    }

    /// Draws the line `n` in `place`. Answers whether it is cut, and what a press on something in
    /// it asks for.
    #[allow(clippy::too_many_arguments)] // where it is drawn, and how
    fn draw(
        &self,
        ui: &Ui,
        id: Id,
        painter: &Painter,
        labels: f32,
        place: Rect,
        n: usize,
        how: How,
    ) -> (bool, Option<Ask>) {
        let look = Look::of(ui);
        let line = &self.lines[n];
        let r = place.round_to_pixels(painter.pixels_per_point());
        if how.lit || how.over {
            let ground = if how.lit { look.select } else { look.hover };
            painter.rect_filled(r, CornerRadius::ZERO, ground);
        }
        if how.active {
            let edge = Rect::from_min_size(r.min, vec2(3.0, r.height()));
            painter.rect_filled(edge, CornerRadius::ZERO, look.accent);
        }
        let middle = r.min.y + ROW / 2.0;
        if let Some(mark) = line.mark {
            let at = pos2(r.min.x + IN / 2.0 + 1.0, middle);
            Icon::of(mark).paint(painter, at, 11.0, look.tone(mark).ink);
        }

        let columns = self.columns(painter, labels, r.width(), line);
        let words = self.words(painter, look, line, columns.wide, how.open);
        let mut cut = words.elided;
        let own = !line.head && !line.label.is_empty() && !line.text.is_empty();
        let above = n.checked_sub(1).map(|n| &self.lines[n]);
        // Where lines stand together that are alike in what they are, it is said once.
        let same = self.heads.is_none()
            && above.is_some_and(|l| l.label == line.label && !l.text.is_empty());
        if own && !same {
            let label = one_line(painter, &line.label, theme::text(), look.weak, labels);
            cut |= label.elided;
            let at = pos2(r.min.x + columns.label, middle - label.size().y / 2.0);
            painter.galley(at, label, look.weak);
        }
        let from = if line.text.is_empty() {
            columns.label
        } else {
            columns.text
        };
        let first = words.rows.first().map_or(0.0, |r| r.height());
        let at = pos2(r.min.x + from, middle - first / 2.0);
        painter.galley(at, words, look.text);

        let mut ask = None;
        let right = pos2(r.min.x + columns.right, middle);
        if line.is_gone() && !self.locked {
            let words = painter.layout_no_wrap(BACK.to_owned(), theme::small(), look.accent);
            let at = Rect::from_min_size(right - vec2(0.0, words.size().y / 2.0), words.size());
            let near = at.expand2(vec2(4.0, 3.0)).intersect(r);
            let press = ui.interact(near, id.with(("back", n)), Sense::CLICK);
            press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, BACK));
            let of = line.name();
            ui.ctx()
                .accesskit_node_builder(press.id, |node| node.set_description(of));
            painter.galley(at.min, words, look.accent);
            if press.hovered() {
                let under = Stroke::new(1.0, look.accent);
                painter.hline(at.x_range(), at.max.y - 0.5, under);
            }
            if press.clicked() {
                ask = Some(Ask::PutBack(vec![n]));
            }
            press.on_hover_cursor(CursorIcon::PointingHand);
        } else if !line.note.is_empty() {
            let words = painter.layout_no_wrap(line.note.to_string(), theme::small(), look.weak);
            let at = right - vec2(0.0, words.size().y / 2.0);
            painter.galley(at, words, look.weak);
        }
        let go = id.with(("go", n));
        let seen = how.over || how.lit || (line.forks() && menu::is_under(ui.ctx(), go));
        if line.leads && !line.is_gone() && seen {
            let at = pos2(r.max.x - WAY / 2.0, middle);
            let near = Rect::from_center_size(at, vec2(WAY - 2.0, ROW - 2.0));
            let press = ui.interact(near, go, Sense::CLICK);
            let words = format!("Go to {}", line.text);
            press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &words));
            if press.hovered() {
                let round = CornerRadius::same(theme::ROUND);
                painter.rect_filled(near, round, look.paper);
            }
            Icon::Go.paint(painter, at, 12.0, look.accent);
            if line.forks() {
                let chosen = menu::under_with(&press, how.forks, |ui| {
                    let ways = line.ways.iter().enumerate();
                    let pressed = ways.filter(|(_, words)| ui.button(*words).clicked());
                    pressed.map(|(way, _)| way).last()
                });
                ask = chosen.flatten().map(|way| Ask::GoTo(n, way)).or(ask);
            } else if press.clicked() {
                ask = Some(Ask::Go(n));
            }
            press
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("{words} (Ctrl+Enter)"));
        }
        if line.door && how.over {
            ui.set_cursor_icon(CursorIcon::PointingHand);
        }
        (cut, ask)
    }

    /// Draws the parts of the line `n`, from `top` on. Answers how high they are.
    #[allow(clippy::too_many_arguments)] // where they are drawn, and by whom
    fn parts(
        &self,
        ui: &mut Ui,
        id: Id,
        state: &mut OutlineState,
        top: f32,
        width: f32,
        n: usize,
        parts: impl FnOnce(&mut Ui, usize, bool),
    ) -> f32 {
        let enter = std::mem::take(&mut state.enter);
        let left = ui.cursor().min.x;
        let known = Rect::from_min_size(pos2(left, top), vec2(width, state.parts));
        let seen = ui.clip_rect().intersects(known);
        if !seen && state.parts > 0.0 && !enter && !state.among {
            return state.parts;
        }
        let look = Look::of(ui);
        let inset = if self.heads.is_some() { UNDER } else { 0.0 } + IN - 6.0;
        let from = pos2(left + inset, top + AROUND);
        let wide = (width - inset - PAD).clamp(40.0, WIDE);
        let ground = ui.painter().add(egui::Shape::Noop);
        let room = Rect::from_min_size(from, vec2(wide, 20_000.0));
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("parts", id))
                .max_rect(room.shrink2(vec2(6.0, 5.0))),
        );
        parts(&mut child, n, enter);
        let place = Rect::from_min_max(from, pos2(room.max.x, child.min_rect().max.y + 6.0));
        let round = CornerRadius::same(theme::ROUND);
        let edge = Stroke::new(1.0, look.line);
        let shape =
            egui::epaint::RectShape::new(place, round, look.panel, edge, StrokeKind::Inside);
        ui.painter().set(ground, shape);

        // The keyboard comes back to the line when it leaves the parts for nowhere.
        let here = ui.memory(|m| m.focused());
        if state.among && here.is_none() && !ui.input(|i| i.pointer.any_pressed()) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        state.among = here.filter(|f| *f != id).is_some_and(|f| {
            let it = ui.ctx().read_response(f);
            it.is_some_and(|r| place.expand(2.0).contains(r.rect.center()))
        });
        let high = place.height() + 2.0 * AROUND;
        if (high - state.parts).abs() > 0.5 {
            state.parts = high;
            ui.ctx().request_repaint();
        }
        high
    }

    /// Draws what stands where a line can be added while none is: at the end of all, and at the end
    /// of the part with the cursor.
    fn ends(&self, ui: &Ui, id: Id, state: &mut OutlineState, now: &Places<'_>, end: f32) {
        if !self.can_add() {
            return;
        }
        let look = Look::of(ui);
        let painter = ui.painter();
        let button = |rect: Rect, name: &str, hint: &str, small: bool| {
            let press = ui.interact(rect, id.with(name), Sense::CLICK);
            press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, hint));
            let over = press.hovered();
            if over {
                painter.rect_filled(rect, CornerRadius::same(theme::ROUND), look.hover);
            }
            let (ink, sign) = if over {
                (look.text, look.accent)
            } else {
                (look.faint, look.faint)
            };
            let at = pos2(rect.min.x + 11.0, rect.center().y);
            Icon::Plus.paint(painter, at, if small { 9.0 } else { 11.0 }, sign);
            let font = if small { theme::small() } else { theme::text() };
            let words = one_line(painter, hint, font, ink, rect.width() - 28.0);
            let y = rect.center().y - words.size().y / 2.0;
            painter.galley(pos2(rect.min.x + 23.0, y), words, ink);
            press.on_hover_cursor(CursorIcon::Text).clicked()
        };
        let part = if self.heads.is_some() && !self.lines.is_empty() {
            ABOVE
        } else {
            0.0
        };
        if !self.ends_with_box(state) {
            let empty = if self.is_empty(state) { ROW } else { 0.0 };
            let from = pos2(now.from.x, end + empty + part + 2.0);
            let rect = Rect::from_min_size(from, vec2(now.width - PAD, ROW));
            if button(rect, "end", self.heads.unwrap_or(self.hint), false) {
                state.add(true);
                ui.ctx().request_repaint();
            }
        }
        if part > 0.0 && state.adding.is_none() {
            let last = self.part(state.cursor()).end - 1;
            let from = pos2(now.from.x + IN + UNDER - 17.0, now.end(last));
            // As wide as its words, where there is room for them.
            let words = painter.layout_no_wrap(self.hint.to_owned(), theme::small(), look.faint);
            let room = (now.from.x + now.width - PAD - from.x).max(0.0);
            let wide = (words.size().x + 30.0).max(220.0).min(room);
            let rect = Rect::from_min_size(from, vec2(wide, ABOVE - 1.0));
            if button(rect, "part", self.hint, true) {
                state.picked.put(row(last));
                state.add(false);
                ui.ctx().request_repaint();
            }
        }
    }

    /// Draws the box a new line is typed in, from `top` on, and answers with what was typed.
    fn add_box(
        &self,
        ui: &mut Ui,
        id: Id,
        state: &mut OutlineState,
        top: f32,
        width: f32,
    ) -> Option<Ask> {
        let (offers, gap) = (self.offers?, self.gap(state)?);
        let look = Look::of(ui);
        let left = ui.cursor().min.x;
        let inset = if self.heads.is_some() && !gap.head {
            IN + UNDER - 18.0
        } else {
            2.0
        };
        let from = pos2(left + inset, top + AROUND);
        let rect = Rect::from_min_max(from, pos2(left + width - 2.0, from.y + FIND));
        let mut child = ui.new_child(UiBuilder::new().id_salt(("adding", id)).max_rect(rect));
        let own = Question::new("line").id(&child);
        let adding = state.adding.as_mut()?;
        if std::mem::take(&mut adding.comes) {
            child.memory_mut(|m| m.request_focus(own));
            (adding.question.here, adding.question.had) = (true, true);
            let end = adding.text.chars().count();
            text::choose(child.ctx(), own, end, end);
            state.reveal = true;
        }
        let (had, was) = (child.memory(|m| m.has_focus(own)), adding.question.here);
        if had {
            wait(&child, self.busy, &mut state.waits);
        }

        // With nothing typed the keys lead away from it.
        let types = ui.input(|i| i.events.iter().any(offer::types));
        let blank = adding.text.trim().is_empty() && !types;
        let blank = blank && !adding.question.offered.are_open();
        let key = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if had && blank {
            let next = self.heads.is_some() && !gap.head;
            if next && key(Key::Enter) {
                // The part is done: the next heading comes after it.
                (adding.head, adding.comes) = (true, true);
                adding.text.clear();
                ui.ctx().request_repaint();
                return None;
            }
            if key(Key::ArrowUp) || key(Key::Enter) {
                return leave(ui, id, state, gap);
            }
        }
        let offer = |text: &str, at: usize| offers(&gap, text, at);
        let hint = match self.heads {
            Some(heads) if gap.head => heads,
            _ => self.hint,
        };
        let answer = Question::new("line")
            .hint(hint)
            .icon(Icon::Plus)
            .offers(&offer)
            .first()
            .show(&mut child, &mut adding.text, &mut adding.question);
        if answer.response.changed() {
            adding.why = None;
        }
        if let Some(why) = &adding.why {
            let room = rect.width() - 30.0;
            let words = one_line(ui.painter(), why, theme::small(), look.ask.ink, room);
            let at = pos2(rect.min.x + 23.0, rect.max.y + 3.0);
            let r = Rect::from_min_size(at, words.size());
            let sign = pos2(rect.min.x + 13.0, r.center().y);
            Icon::Ask.paint(ui.painter(), sign, 11.0, look.ask.ink);
            let told = ui.interact(r, id.with("why"), Sense::hover());
            told.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, why));
            ui.painter().galley(r.min, words, look.ask.ink);
        }
        let typed = adding.text.trim();
        if answer.asked && !typed.is_empty() {
            return Some(Ask::Add(gap, typed.to_owned()));
        }
        if was && adding.text.is_empty() && !ui.memory(|m| m.has_focus(own)) {
            // Whoever goes elsewhere with nothing typed is done with it.
            if ui.memory(|m| m.focused().is_none()) && !ui.input(|i| i.pointer.any_pressed()) {
                return leave(ui, id, state, gap);
            }
            state.adding = None;
            ui.ctx().request_repaint();
        }
        None
    }
}

/// The box is gone, and the keyboard is on the line before it.
fn leave(ui: &Ui, id: Id, state: &mut OutlineState, gap: Gap) -> Option<Ask> {
    state.adding = None;
    if let Some(last) = gap.after {
        state.go_to(last);
    }
    ui.memory_mut(|m| m.request_focus(id));
    ui.ctx().request_repaint();
    None
}

/// Keeps what is typed behind an Enter for the lines as they will be after it: what `waits` is
/// typed when the program isn't `busy` any more.
fn wait(ui: &Ui, busy: bool, waits: &mut Vec<Event>) {
    let mut typed = std::mem::take(waits);
    ui.input_mut(|i| {
        i.events.retain(|e| {
            let is = matches!(e, Event::Key { .. } | Event::Text(_) | Event::Paste(_));
            if is {
                typed.push(e.clone());
            }
            !is
        });
        let enter = typed.iter().position(|e| {
            let Event::Key { key, pressed, .. } = e else {
                return false;
            };
            *key == Key::Enter && *pressed
        });
        let now = enter.map_or(typed.len(), |at| at + 1);
        *waits = typed.split_off(if busy { 0 } else { now });
        i.events.append(&mut typed);
    });
    if !busy && !waits.is_empty() {
        ui.ctx().request_repaint();
    }
}
