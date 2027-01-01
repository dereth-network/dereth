//! What lies over the picture: what the pointer is on, the handles of what is chosen, the box
//! that is drawn, where north is, and the way back out of a dungeon.
//!
//! The picture is dark in both looks, and so is what lies over it.

use std::sync::Arc;

use dereth_primitives::num::math;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Painter, Pos2, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
};
use glam::DVec3;
use lyceum_annals::tell::{count, number};
use lyceum_annals::timeline::Seen;
use lyceum_annals::ItemId;
use lyceum_stage::Place;
use lyceum_widgets::theme::{self, DARK, PAD, ROUND};
use lyceum_widgets::{Icon, Mark};

use super::eye::{Stood, Way};
use super::found::{self, Found, Layer};
use super::hand::{Hand, Met, BEYOND};
use super::names::Pen;
use super::sight::World;
use super::{changed, place_of, ways, Brings, Map, Scene};
use crate::draw;
use crate::files::{Act, Said};
use crate::panel::Now;

/// How far from what is chosen the ring around it is, in the window's points, and how high the
/// arrow over it.
const RING: f64 = 46.0;
const ARROW: f64 = 64.0;
/// How large a handle is to take.
const HANDLE: f32 = 20.0;
/// How many of the window's points a meter has at least where something is turned or raised: from
/// farther away the ring only says where it is.
const NEAR: f64 = 0.5;

/// What the pointer is told of what it is on.
#[derive(Clone, Debug)]
pub(super) struct Tag {
    /// What it is on, in which month and in which picture.
    of: (Met, usize, u64),
    name: String,
    note: String,
    mark: Option<Mark>,
    /// The thing it is on, and the month it stands there in.
    thing: Option<(ItemId, usize)>,
}

impl Map {
    /// Draws what lies over the picture `r`, and does what its handles are used for.
    pub(super) fn over(
        &mut self,
        ui: &mut Ui,
        r: &Response,
        scene: &Scene<'_>,
        world: &mut World,
        stood: &mut Stood,
    ) {
        // Where the picture is looked at from by the end of this frame.
        let lens = stood.eye.lens(scene.size);
        let mut pen = Pen::new(ui, scene, &lens, stood);
        if let Some((point, name)) = self.spot.as_ref().filter(|s| stood.has(world, s.0.cell)) {
            pen.point(place_of(*point), name);
        }
        let to = scene.starts.flatten().and_then(|s| pen.starts(s));
        pen.places();
        self.rings(ui, scene, stood, &|at| pen.on(at));
        self.handles(ui, scene, &lens, world, stood);
        let at = ui.input(|i| i.pointer.hover_pos());
        if let Hand::Box(from, _) = self.hand {
            if let Some(to) = at.or(r.interact_pointer_pos()) {
                let rect = Rect::from_two_pos(from, to).intersect(scene.rect);
                let ink = DARK.accent;
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, ink.gamma_multiply(0.12));
                let edge = Stroke::new(1.0, ink);
                ui.painter()
                    .rect_stroke(rect, CornerRadius::ZERO, edge, StrokeKind::Inside);
            }
        }
        let corner = scene.rect.right_top() + vec2(-30.0, 30.0);
        if north(ui, corner, stood) {
            self.takes = true;
        }
        if whole(ui, corner + vec2(0.0, 42.0), stood.place) {
            self.brings = Some(Brings::All);
            self.takes = true;
        }
        let first = scene.rect.min + vec2(10.0, 10.0);
        let (mut next, mut lines) = (first, 0.0);
        if let Place::Dungeon(block) = stood.place {
            let (r, after) = chip(ui, next, "Exit Dungeon", Some(Icon::Left), None);
            next = said(ui, after, &scene.dungeon(block));
            if let Some((says, lacks)) = scene.lacks {
                let words = match (says, lacks) {
                    (0, _) => "The DAT files have no rooms for this dungeon".to_owned(),
                    (_, 1) => format!("1 of its {says} rooms is missing from the DAT files"),
                    _ => format!("{lacks} of its {says} rooms are missing from the DAT files"),
                };
                next = said(ui, next, &words);
            }
            if r.clicked() {
                stood.leave();
                self.takes = true;
            }
            let below = first + vec2(0.0, LINE + BETWEEN);
            let (n, pressed) = ways::show(ui, scene, block, below);
            lines = n;
            self.takes |= pressed;
        }
        if let Some(among) = &self.asked.among {
            let words = format!("Showing only {}", among.title);
            let (r, after) = chip(ui, next, &words, None, Some(Icon::Cross));
            next = after;
            if r.on_hover_text("Show everything").clicked() {
                self.asked.among = None;
                self.ask_again();
            }
        }
        if self.starts {
            // Below what there is to say of where one is.
            if next.x > first.x {
                lines += 1.0;
            }
            self.says_starts(ui, scene, first + vec2(0.0, lines * (LINE + BETWEEN)));
            lines += 1.0;
        } else if next.x > first.x {
            lines += 1.0;
        }
        self.says_changed(
            ui,
            scene,
            stood.place,
            first + vec2(0.0, lines * (LINE + BETWEEN)),
        );
        if let Some(spot) = to {
            self.takes = true;
            self.brings = Some(if spot.is_inside() {
                stood.enter(spot.block());
                Brings::All
            } else {
                Brings::Land(vec![spot.block()])
            });
        }
        self.point_at(ui, r, scene, (world, stood), at);
    }

    /// Says who says where characters start, from `at` on, until a person has seen enough of it.
    fn says_starts(&mut self, ui: &Ui, scene: &Scene<'_>, at: Pos2) {
        let words = "Starting locations";
        let (r, next) = chip(ui, at, words, None, Some(Icon::Cross));
        match scene.starts {
            None => {}
            Some(None) => {
                said(ui, next, "Needs the DAT files, which are missing");
            }
            Some(Some(starts)) => {
                said(ui, next, &starts.says(scene.now));
            }
        }
        if r.on_hover_text("Hide starting locations").clicked() {
            self.starts = false;
        }
    }

    /// Says what the pointer is on, and shows what a press would do.
    fn point_at(
        &mut self,
        ui: &Ui,
        r: &Response,
        scene: &Scene<'_>,
        (world, stood): (&World, &Stood),
        at: Option<Pos2>,
    ) {
        let free = matches!(self.hand, Hand::Free) && self.put.is_none();
        let shape = match &self.hand {
            Hand::Pan(_) | Hand::Orbit | Hand::Move(..) => Some(CursorIcon::Grabbing),
            Hand::Box(..) => Some(CursorIcon::Crosshair),
            _ => None,
        };
        if let Some(shape) = shape {
            ui.ctx().set_cursor_icon(shape);
        }
        let Some(at) = at.filter(|_| free && r.hovered()) else {
            (self.on, self.tag) = (None, None);
            return;
        };
        let asked = (at, world.stage.work().pictures);
        let met = match self.on {
            Some((was, met)) if was == asked => met,
            _ => self.met(scene, world, stood, at),
        };
        self.on = Some((asked, met));
        if met == Met::Other {
            self.tag = None;
            return;
        }
        let of = (met, scene.now.at, scene.now.picture.revision);
        if self.tag.as_ref().is_none_or(|t| t.of != of) {
            self.tag = self.tell(of, scene, world);
        }
        let Some(tag) = &self.tag else { return };
        let mut spawns = None;
        if let Some((item, at)) = tag.thing {
            let (now, picture) = (scene.now, Arc::clone(scene.now.picture));
            let key = (item, at, picture.revision);
            self.spawns
                .want(now.jobs, &key, move || found::spawns(&picture, item, at));
            let said = self.spawns.get().filter(|_| self.spawns.has(&key));
            spawns = said.and_then(|s| s.as_deref());
        }
        let holds = tag.thing.is_some_and(|t| self.chosen.contains(&t.0));
        if !matches!(met, Met::Land(_)) {
            ui.ctx().set_cursor_icon(if holds {
                CursorIcon::Grab
            } else {
                CursorIcon::PointingHand
            });
        }
        tag.paint(ui.painter(), at, scene.rect, spawns);
    }

    /// What there is to say of what the pointer is on.
    fn tell(&self, of: (Met, usize, u64), scene: &Scene<'_>, world: &World) -> Option<Tag> {
        let now = scene.now;
        let (block, deep) = match of.0 {
            Met::Thing(n) => {
                let item = world.places.item(n)?;
                let t = now.look(item)?;
                return Some(Tag {
                    of,
                    name: t.title.clone(),
                    note: since(now, t.seen),
                    mark: draw::mark(t.seen),
                    thing: Some((item, t.month)),
                });
            }
            Met::Count(block) => (block, false),
            Met::Dungeon(block) => (block, true),
            Met::Land(block) => {
                let did = scene.land?.did(block)?;
                return Some(Tag {
                    of,
                    name: format!("Landblock {block:04X}"),
                    note: draw::capital(&changed::says(did)),
                    mark: Some(Mark::Changed),
                    thing: None,
                });
            }
            Met::Other => return None,
        };
        let counts = self.counted(scene, world, block, deep);
        let all: usize = counts.iter().sum();
        let mut said = vec![count(all, "placement")];
        for (layer, n) in Layer::ALL.into_iter().zip(counts).skip(1) {
            if n > 0 {
                let word = match layer {
                    Layer::New => "added",
                    Layer::Changed => "changed",
                    Layer::Gone => "removed",
                    _ => "added later",
                };
                said.push(format!("{} {word}", number(n)));
            }
        }
        Some(Tag {
            of,
            name: if deep {
                scene.dungeon(block)
            } else {
                format!("Landblock {block:04X}")
            },
            note: format!(
                "{}. Click to {}.",
                said.join(", "),
                if deep { "enter" } else { "zoom in" }
            ),
            mark: None,
            thing: None,
        })
    }

    /// How many of what is shown and meant stands in the landblock `block`, or `deep` in its
    /// dungeon, by how it stands to the month.
    fn counted(
        &self,
        scene: &Scene<'_>,
        world: &World,
        block: u16,
        deep: bool,
    ) -> [usize; Layer::ALL.len()] {
        let everything = Found::default();
        let found = self.found.get().unwrap_or(&everything);
        let mut out = found.within(&world.places, (block, scene.month), |s| {
            deep == (s.is_inside() && !world.stage.is_housed(s.cell))
        });
        for (n, shown) in out.iter_mut().zip(self.layers.0) {
            *n *= usize::from(shown);
        }
        out
    }

    /// The ring that turns what is chosen, and the arrow that raises it.
    fn handles(
        &mut self,
        ui: &mut Ui,
        scene: &Scene<'_>,
        lens: &lyceum_stage::Lens,
        world: &mut World,
        stood: &mut Stood,
    ) {
        if stood.eye.way.is_level() || self.put.is_some() {
            return;
        }
        let Some((center, heading)) = self.handled(scene, world, stood) else {
            return;
        };
        let meter = lens.points_a_meter(center) / f64::from(scene.sheet.density);
        let place = |at: DVec3| lens.project(at).map(|p| scene.sheet.place(p));
        let Some(middle) = place(center).filter(|p| scene.rect.expand(BEYOND).contains(*p)) else {
            return;
        };
        let far = RING / meter;
        let around = |degrees: f64| {
            let (s, c) = math::sin_cos(degrees.to_radians());
            place(center + DVec3::new(s, c, 0.0) * far)
        };
        let ring: Vec<Pos2> = (0..=48)
            .filter_map(|i| around(f64::from(i) * 7.5))
            .collect();
        let painter = ui.painter().clone();
        let faint = Color32::from_rgba_unmultiplied(255, 255, 255, 90);
        painter.add(Shape::line(ring, Stroke::new(1.0, faint)));
        if meter < NEAR {
            return;
        }
        if let Some(knob) = around(heading) {
            let turning = matches!(self.hand, Hand::Turn(..));
            self.handle(ui, scene, world, stood, knob, true);
            painter.line_segment([middle, knob], Stroke::new(1.0, faint));
            grab(&painter, knob, turning);
            if turning {
                let words = format!("{:.0}°", heading.rem_euclid(360.0));
                note(
                    &painter,
                    knob + vec2(14.0, 0.0),
                    Align2::LEFT_CENTER,
                    &words,
                );
            }
        }
        if stood.eye.way != Way::Free {
            return;
        }
        let top = place(center + DVec3::Z * (ARROW / meter));
        if let Some(top) = top.filter(|t| t.distance(middle) > 24.0) {
            let raising = matches!(self.hand, Hand::Raise(..));
            self.handle(ui, scene, world, stood, top, false);
            painter.line_segment([middle, top], Stroke::new(1.0, faint));
            grab(&painter, top, raising);
            Icon::Up.paint(&painter, top - vec2(0.0, 13.0), 10.0, faint);
            if let Hand::Raise(carry, _) = &self.hand {
                let words = format!("{:+.1} m", carry.up);
                note(&painter, top + vec2(14.0, 0.0), Align2::LEFT_CENTER, &words);
            }
        }
    }

    /// The handle at `on`, which turns or raises what is chosen.
    fn handle(
        &mut self,
        ui: &Ui,
        scene: &Scene<'_>,
        world: &mut World,
        stood: &mut Stood,
        on: Pos2,
        turns: bool,
    ) {
        let rect = Rect::from_center_size(on, egui::Vec2::splat(HANDLE));
        let (name, words) = if turns {
            ("turn", "Rotate")
        } else {
            ("raise", "Raise or lower")
        };
        // No stop for Tab: the arrows do the same.
        let r = ui.interact(rect, ui.id().with(name), Sense::DRAG);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, words));
        let (at, origin, held) = ui.input(|i| {
            let p = &i.pointer;
            (p.latest_pos(), p.press_origin(), i.modifiers)
        });
        let Some(at) = at else { return };
        if r.drag_started() {
            self.take_handle(scene, world, stood, turns, origin.unwrap_or(at));
        }
        self.pull(&r, scene, world, stood, (at, held));
        let shape = if turns {
            CursorIcon::Grab
        } else {
            CursorIcon::ResizeVertical
        };
        let r = r.on_hover_and_drag_cursor(shape);
        if turns {
            r.on_hover_text("Rotate. Hold Shift for 15° steps.");
        } else {
            r.on_hover_text("Raise or lower");
        }
    }
}

impl Tag {
    /// All of it in one line, for who can't see it.
    pub fn said(&self) -> String {
        format!("{}. {}", self.name, self.note)
    }

    /// Says it beside the pointer at `at`, inside `rect`, and what it `spawns`.
    fn paint(&self, painter: &Painter, at: Pos2, rect: Rect, spawns: Option<&str>) {
        let line =
            |words: &str, font, ink| (painter.layout_no_wrap(words.to_owned(), font, ink), ink);
        let ink = self.mark.map_or(DARK.weak, |m| DARK.tone(m).ink);
        let mut lines = vec![
            line(&self.name, theme::bold(), DARK.text),
            line(&self.note, theme::small(), ink),
        ];
        lines.extend(spawns.map(|b| line(b, theme::small(), DARK.weak)));
        let size = lines.iter().fold(egui::Vec2::ZERO, |size, (words, _)| {
            vec2(size.x.max(words.size().x), size.y + words.size().y)
        });
        let size = size + vec2(2.0 * PAD, 8.0);
        let mut min = at + vec2(14.0, 16.0);
        if min.x + size.x > rect.max.x {
            min.x = at.x - 10.0 - size.x;
        }
        if min.y + size.y > rect.max.y {
            min.y = at.y - 10.0 - size.y;
        }
        let place = Rect::from_min_size(min.max(rect.min), size);
        ground(painter, place);
        let mut at = place.min + vec2(PAD, 4.0);
        for (words, ink) in lines {
            let high = words.size().y;
            painter.galley(at, words, ink);
            at.y += high;
        }
    }
}

/// Since when a thing stands so, or when it comes.
fn since(now: &Now<'_>, seen: Seen) -> String {
    let month = |l: u16| now.month(usize::from(l));
    let here = now.month(now.at);
    match seen {
        Seen::New if now.at == 0 => format!("Since {here}"),
        Seen::New => format!("Added in {here}"),
        Seen::Changed => format!("Changed in {here}"),
        Seen::Removed => format!("Removed in {here}"),
        Seen::Earlier(l) => format!("Since {}", month(l)),
        Seen::Later(l) => format!("Added in {}", month(l)),
        Seen::Gone(l) => format!("Removed in {}", month(l)),
        Seen::Never => String::new(),
    }
}

/// A dark ground for words over the picture.
fn ground(painter: &Painter, rect: Rect) {
    let round = CornerRadius::same(ROUND);
    let [r, g, b, _] = DARK.panel.to_array();
    painter.rect_filled(rect, round, Color32::from_rgba_unmultiplied(r, g, b, 235));
    let edge = Stroke::new(1.0, DARK.edge);
    painter.rect_stroke(rect, round, edge, StrokeKind::Inside);
}

/// A few words over the picture, on a ground of their own. Where they are.
fn note(painter: &Painter, at: Pos2, side: Align2, words: &str) -> Rect {
    let words = painter.layout_no_wrap(words.to_owned(), theme::small(), DARK.weak);
    let rect = side.anchor_size(at, words.size() + vec2(2.0 * PAD, 6.0));
    ground(painter, rect);
    painter.galley(rect.min + vec2(PAD, 3.0), words, DARK.weak);
    rect
}

/// Has the words that are painted in `rect` be read by who can't see them.
pub(super) fn label(ui: &Ui, rect: Rect, words: &str) -> Response {
    let r = ui.interact(rect, ui.id().with(words), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, words));
    r
}

/// How high what is said at the upper left of the picture is.
pub(super) const LINE: f32 = 23.0;
/// How far one is from the next, below it and beside it.
pub(super) const BETWEEN: f32 = 6.0;

/// Says `words` at the upper left of the picture, from `at` on; where the next one begins.
pub(super) fn said(ui: &Ui, at: Pos2, words: &str) -> Pos2 {
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(words.to_owned(), theme::text(), DARK.text);
    let place = Rect::from_min_size(at, vec2(galley.size().x + 2.0 * PAD, LINE));
    ground(painter, place);
    let up = (LINE - galley.size().y) * 0.5;
    painter.galley(place.min + vec2(PAD, up), galley, DARK.text);
    label(ui, place, words);
    pos2(place.max.x + BETWEEN, at.y)
}

/// The same to press, with a shape before the words or behind them.
pub(super) fn chip(
    ui: &Ui,
    at: Pos2,
    words: &str,
    before: Option<Icon>,
    behind: Option<Icon>,
) -> (Response, Pos2) {
    const SHAPE: f32 = 15.0;
    let painter = ui.painter();
    let galley = lyceum_widgets::one_line(painter, words, theme::text(), DARK.accent, 260.0);
    let room = |icon: Option<Icon>| if icon.is_some() { SHAPE } else { 0.0 };
    let wide = galley.size().x + 2.0 * PAD + room(before) + room(behind);
    let place = Rect::from_min_size(at, vec2(wide, LINE));
    let r = ui.interact(place, ui.id().with(words), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, words));
    ground(painter, place);
    if r.hovered() || r.has_focus() {
        let edge = Stroke::new(1.0, DARK.accent);
        painter.rect_stroke(place, CornerRadius::same(ROUND), edge, StrokeKind::Inside);
    }
    let middle = place.center().y;
    if let Some(icon) = before {
        icon.paint(
            painter,
            pos2(place.min.x + PAD + 4.0, middle),
            11.0,
            DARK.accent,
        );
    }
    if let Some(icon) = behind {
        icon.paint(
            painter,
            pos2(place.max.x - PAD - 4.0, middle),
            9.0,
            DARK.accent,
        );
    }
    let from = pos2(
        place.min.x + PAD + room(before),
        middle - galley.size().y * 0.5,
    );
    painter.galley(from, galley, DARK.accent);
    (r, pos2(place.max.x + BETWEEN, at.y))
}

/// A point to take something by.
fn grab(painter: &Painter, at: Pos2, on: bool) {
    let ink = if on { DARK.accent } else { Color32::WHITE };
    painter.circle(at, 5.0, ink, Stroke::new(1.5, DARK.page));
}

/// Says whose land the picture shows. What a person presses to have the month's own.
pub(super) fn land(ui: &Ui, rect: Rect, said: &Said) -> Option<Act> {
    /// Room for what is pressed.
    const ACT: f32 = 90.0;
    let painter = ui.painter();
    let wide = (rect.width() - ACT - 2.0 * PAD - 16.0).max(0.0);
    let words = lyceum_widgets::one_line(painter, &said.words, theme::small(), DARK.weak, wide);
    let size = vec2(words.size().x + 2.0 * PAD, LINE);
    let at = rect.left_bottom() + vec2(8.0, -8.0 - LINE);
    let place = Rect::from_min_size(at, size);
    ground(painter, place);
    let up = (LINE - words.size().y) * 0.5;
    let whole = !words.elided;
    painter.galley(place.min + vec2(PAD, up), words, DARK.weak);
    let r = label(ui, place, &said.words);
    if !whole {
        r.on_hover_text(&said.words);
    }
    let act = said.act?;
    let (r, _) = chip(ui, pos2(place.max.x + 6.0, at.y), act.words(), None, None);
    r.clicked().then_some(act)
}

/// A round button of the picture around `center`, and the color of its rim.
fn round(ui: &Ui, center: Pos2, words: &str) -> Response {
    let place = Rect::from_center_size(center, egui::Vec2::splat(36.0));
    let r = ui.interact(place, ui.id().with(words), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, words));
    let [red, green, blue, _] = DARK.panel.to_array();
    let fill = Color32::from_rgba_unmultiplied(red, green, blue, 235);
    let on = r.hovered() || r.has_focus();
    let edge = if on { DARK.accent } else { DARK.edge };
    let edge = Stroke::new(1.0, edge);
    ui.painter().circle(center, 17.0, fill, edge);
    r
}

/// Where north is, around `center`: a press turns the map. Whether it did.
fn north(ui: &Ui, center: Pos2, stood: &mut Stood) -> bool {
    let r = round(ui, center, "Rotate map");
    let painter = ui.painter();
    // LINT-OK: a direction on the display.
    #[allow(clippy::cast_possible_truncation)]
    let (s, c) = {
        let (s, c) = math::sin_cos(stood.eye.north().to_radians());
        (s as f32, c as f32)
    };
    let to = |along: f32, aside: f32| center + vec2(s * along + c * aside, -c * along + s * aside);
    let needle = vec![to(15.0, 0.0), to(7.0, 4.0), to(7.0, -4.0)];
    painter.add(Shape::convex_polygon(needle, DARK.accent, Stroke::NONE));
    painter.text(
        center - vec2(s, -c) * 2.0,
        Align2::CENTER_CENTER,
        "N",
        theme::small_bold(),
        DARK.text,
    );
    let turns = r.on_hover_text("Rotate map").clicked();
    if turns {
        stood.eye.turn();
    }
    turns
}

/// The button around `center` that brings all of `place` into the picture. Whether it was pressed.
fn whole(ui: &Ui, center: Pos2, place: Place) -> bool {
    let words = match place {
        Place::Outdoors => "Show whole world",
        Place::Dungeon(_) => "Show whole dungeon",
    };
    let r = round(ui, center, words);
    // The corners of a picture that everything is in.
    let line = Stroke::new(1.5, DARK.text);
    for side in [
        vec2(1.0, 1.0),
        vec2(1.0, -1.0),
        vec2(-1.0, -1.0),
        vec2(-1.0, 1.0),
    ] {
        let to = |x: f32, y: f32| center + side * vec2(x, y);
        let corner = vec![to(6.5, 2.5), to(6.5, 6.5), to(2.5, 6.5)];
        ui.painter().add(Shape::line(corner, line));
    }
    r.on_hover_text(format!("{words} (Home)")).clicked()
}
