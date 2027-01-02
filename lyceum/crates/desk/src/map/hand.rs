//! What a hand does on the map: with the pointer, its wheel and the keys.

use dereth_primitives::num::math;
use egui::{
    Align, Event, EventFilter, Key, Label, Layout, Modifiers, PointerButton, Pos2, Rect, Response,
    RichText, Ui, Vec2,
};
use glam::DVec3;
use lyceum_annals::stands::Point;
use lyceum_annals::tell::count;
use lyceum_annals::{ItemId, Read, What as Act};
use lyceum_stage::{outdoors, Place, Stage, Thing, What};
use lyceum_widgets::menu;

use super::bar::fixed;
use super::carry::Carry;
use super::eye::{Stood, Way};
use super::found::{self, Layer};
use super::places::{class_of, one_of};
use super::sight::World;
use super::{Brings, Map, Scene};
use crate::desk::Land;
use crate::draw;
use crate::files::{lacks_land, NO_LAND};
use crate::page::{Among, Page};
use crate::panel::{Now, Wish};
use crate::playing::Ask;
use crate::stands::{self, Stand};
use crate::verbs::{self, Verb};

/// How much nearer the map comes for each point the wheel turns: from the whole island to a house
/// in twenty notches.
const NEARER: f64 = 0.005;
/// How near the pointer has to be to something to find it, in the window's points.
const REACH: f32 = 6.0;
/// How far a press may move and still be one.
const STILL: f32 = 4.0;
/// How far the arrow keys move something, in meters, and with Shift; how far they turn it, in
/// degrees, and with Shift.
const STEP: [f64; 2] = [0.1, 1.0];
const TURN: [f64; 2] = [15.0, 1.0];
/// The steps a turned knob keeps to while Shift is held, in degrees.
const NOTCH: f64 = 15.0;
/// How far beside what it is like another is made, in meters.
const BESIDE: f64 = 1.0;
/// How far the arrow keys move the map itself, in heights of its picture.
const PART: f64 = 0.125;
/// How far outside the picture something may stand that still reaches into it, in the window's
/// points.
pub(super) const BEYOND: f32 = 80.0;

/// What the pointer holds from its press until it lets go.
#[derive(Debug, Default)]
pub(super) enum Hand {
    #[default]
    Free,
    /// The picture: this place of the world stays under the pointer.
    Pan(DVec3),
    /// The free eye, around what it looks at.
    Orbit,
    /// A box, from here on; with whether what is in it is chosen besides what was.
    Box(Pos2, bool),
    /// What is chosen, taken at this place of the world.
    Move(Carry, DVec3),
    /// The knob that turns it, and how far from its own direction it was taken.
    Turn(Carry, f64),
    /// The arrow that raises it, taken at this height.
    Raise(Carry, f64),
}

/// How far the arrow keys carry something new over the picture, in the window's points, and with
/// Shift.
const CARRY: [f32; 2] = [8.0, 64.0];
/// How near the picture's edge they carry it before the map moves instead.
const EDGE: f32 = 24.0;
/// How far a key turns the wheel.
const NOTCH_OF_WHEEL: f64 = 50.0;

/// Something new the pointer, or the arrow keys, carry until it is put down.
#[derive(Debug)]
pub(super) struct Put {
    /// What it is one of, by its number, and what that is called.
    class: i64,
    pub title: String,
    thing: Thing,
    turn: f64,
    /// By which point of the window it is held.
    by: Option<Pos2>,
    /// Where in the world that is, where there is something to stand on.
    carry: Option<Carry>,
}

/// What the right button was pressed on.
#[derive(Clone, Debug)]
pub(super) struct Pressed {
    items: Vec<ItemId>,
    /// What one could put down on the ground there: what the form shows, or what that is one of.
    class: Option<(ItemId, String)>,
    /// Where a character could stand there.
    stand: Option<Stand>,
    /// What of the land is there.
    land: Option<Land>,
}

impl Pressed {
    /// The lines of the menu.
    pub fn menu(&self, ui: &mut Ui, now: &Now<'_>) {
        if let Some(stand) = self.stand.as_ref().filter(|_| now.play.is_some()) {
            if ui.button("Play from Here").clicked() {
                now.wish(Wish::Play(Ask::At(stand.clone())));
            }
            ui.separator();
        }
        let land = self.land.filter(|_| now.edits_land());
        if let Some(land) = land {
            let r = ui.button("Edit Land Here");
            let r = r.on_hover_text("Terrain, buildings, objects and dungeons");
            if r.clicked() {
                now.wish(Wish::EditLand(land));
            }
            if !self.items.is_empty() || self.class.is_some() {
                ui.separator();
            }
        }
        if !self.items.is_empty() {
            verbs::menu_on_map(ui, now, &self.items);
            ui.separator();
            if ui.button("Show in List").clicked() {
                now.wish(Wish::Open(Page::of(Among {
                    title: count(self.items.len(), "selected placement"),
                    items: self.items.clone(),
                    ..Among::default()
                })));
            }
        } else {
            if let Some((class, title)) = &self.class {
                if ui.button(format!("Place {title}")).clicked() {
                    now.wish(Wish::Put(*class));
                }
            }
            if land.is_some() {
                return;
            }
            if self.class.is_some() {
                ui.separator();
            }
            ui.set_max_width(320.0);
            let words = format!(
                "Terrain and buildings come from the DAT files. {}",
                fixed(now)
            );
            // As wide as its words need, not each line as wide as the menu.
            let left = Layout::top_down(Align::LEFT);
            ui.with_layout(left, |ui| {
                ui.add(Label::new(RichText::new(words).weak()).wrap());
            });
        }
    }
}

/// What a point of the picture shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Met {
    /// One of the world's things, by its number here.
    Thing(u32),
    /// The mark of a landblock, or of its dungeon.
    Count(u16),
    Dungeon(u16),
    /// The land of a landblock the month changed, when that is what is meant.
    Land(u16),
    /// The land, something of the data files' own, or nothing.
    Other,
}

impl Map {
    /// Does what the pointer does over the picture `r`.
    pub(super) fn point(
        &mut self,
        ui: &Ui,
        r: &Response,
        scene: &Scene<'_>,
        world: &mut World,
        stood: &mut Stood,
    ) {
        let (at, origin, held) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.press_origin(),
                i.modifiers,
            )
        });
        let Some(at) = at else { return };
        self.wheel(ui, r, scene, world, stood);
        if r.drag_started() {
            r.request_focus();
            let from = origin.unwrap_or(at);
            self.took = (from, true);
            self.hand = self.take(r, scene, world, stood, (from, held));
        }
        if r.dragged() {
            let (from, still) = &mut self.took;
            *still &= at.distance(*from) < STILL;
            self.drag(r, scene, world, stood, (at, held));
        }
        let mut pressed = r.clicked();
        if r.drag_stopped() {
            let hand = std::mem::take(&mut self.hand);
            let still = matches!(hand, Hand::Pan(_) | Hand::Move(..) | Hand::Box(..));
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                // Egui lets go of everything with this key: it stays where it was.
            } else if self.took.1 && still {
                // One that took its time but went nowhere is a press.
                pressed = r.drag_stopped_by(PointerButton::Primary);
            } else {
                self.let_go(hand, scene, world, stood, at);
            }
        }
        // A pointer that lies still leaves it to the keys.
        let moves = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) || pressed;
        if let Some(put) = self.put.as_mut().filter(|_| moves && r.contains_pointer()) {
            put.by = Some(at);
        }
        if pressed {
            r.request_focus();
            self.carry(scene, world, stood);
            if self.put.is_some() {
                self.put_down(scene, world, held.shift);
            } else {
                self.press(scene, world, stood, (at, held));
            }
        }
        if r.secondary_clicked() {
            r.request_focus();
            if self.put.take().is_none() {
                self.ask_what(scene, world, stood, at);
            }
        }
    }

    /// Holds what is about to be put down where it is carried: at first in the picture's middle.
    pub(super) fn carry(&mut self, scene: &Scene<'_>, world: &World, stood: &Stood) {
        let Some(put) = &mut self.put else { return };
        let at = *put.by.get_or_insert(scene.rect.center());
        if let Some(on) = down(&world.stage, scene, stood, at) {
            put.carry = Some(Carry::new(put.thing, on, put.turn));
        }
    }

    /// Comes nearer to what is under the pointer, or goes farther from it.
    fn wheel(
        &mut self,
        ui: &Ui,
        r: &Response,
        scene: &Scene<'_>,
        world: &World,
        stood: &mut Stood,
    ) {
        let Some(at) = r.hover_pos().filter(|_| r.contains_pointer()) else {
            return;
        };
        let by = ui.input_mut(|i| {
            let turned = std::mem::take(&mut i.smooth_scroll_delta);
            f64::from(i.zoom_delta()) * math::exp(f64::from(turned.y) * NEARER)
        });
        if (by - 1.0).abs() > 1e-6 {
            let at = held_at(&world.stage, scene, stood, at);
            stood.eye.zoom(by, at);
        }
    }

    /// What the pointer takes hold of where it was pressed.
    fn take(
        &self,
        r: &Response,
        scene: &Scene<'_>,
        world: &World,
        stood: &Stood,
        (from, held): (Pos2, Modifiers),
    ) -> Hand {
        if !r.drag_started_by(PointerButton::Primary) {
            let looks = r.drag_started_by(PointerButton::Secondary) && stood.eye.way == Way::Free;
            return if looks {
                Hand::Orbit
            } else {
                Hand::Pan(held_at(&world.stage, scene, stood, from))
            };
        }
        if held.shift && self.put.is_none() {
            return Hand::Box(from, held.command);
        }
        if let (Met::Thing(n), None) = (self.met(scene, world, stood, from), &self.put) {
            let chosen = self.here(scene, world, stood);
            let carry = chosen
                .contains(&n)
                .then(|| Carry::take(world, &chosen, scene.month))
                .flatten();
            if let Some(mut carry) = carry {
                carry.grounded = !stood.eye.way.is_level();
                let at = grip(&world.stage, scene, stood, &carry, from);
                return Hand::Move(carry, at);
            }
        }
        Hand::Pan(held_at(&world.stage, scene, stood, from))
    }

    /// The pointer moves with what it holds.
    fn drag(
        &mut self,
        r: &Response,
        scene: &Scene<'_>,
        world: &World,
        stood: &mut Stood,
        (at, held): (Pos2, Modifiers),
    ) {
        match &mut self.hand {
            Hand::Free | Hand::Box(..) => {}
            Hand::Orbit => stood.eye.orbit(r.drag_delta()),
            Hand::Pan(from) => {
                if let Some(to) = across(scene, stood, *from, at) {
                    stood.eye.pan(*from, to);
                }
            }
            Hand::Move(carry, from) => {
                let to = grip(&world.stage, scene, stood, carry, at);
                let by = to - *from;
                carry.by = by.truncate();
                if carry.grounded {
                    carry.rise = by.z;
                } else {
                    carry.up = by.z;
                }
            }
            Hand::Turn(carry, from) => {
                if let Some(to) = aim(scene, carry, at) {
                    let mut by = to - *from;
                    if held.shift {
                        // To a notch of the compass, not of where it was.
                        let own = carry.heading() - carry.turn;
                        by = ((own + by) / NOTCH).round() * NOTCH - own;
                    }
                    carry.turn = (by + 180.0).rem_euclid(360.0) - 180.0;
                }
            }
            Hand::Raise(carry, from) => {
                if let Some(to) = level(scene, carry, at) {
                    carry.up = to - *from;
                }
            }
        }
    }

    /// The pointer lets go of `hand` at `at`.
    fn let_go(
        &mut self,
        hand: Hand,
        scene: &Scene<'_>,
        world: &mut World,
        stood: &Stood,
        at: Pos2,
    ) {
        match hand {
            Hand::Free | Hand::Pan(_) | Hand::Orbit => {}
            Hand::Box(from, more) => {
                let mut all = if more {
                    self.chosen.clone()
                } else {
                    Vec::new()
                };
                for n in self.boxed(scene, world, stood, from, at) {
                    all.extend(world.places.item(n).filter(|i| !all.contains(i)));
                }
                if all.is_empty() {
                    all.extend(self.kept(scene.now, world));
                }
                self.choose(scene.now, all);
            }
            Hand::Move(carry, _) | Hand::Turn(carry, _) | Hand::Raise(carry, _) => {
                self.give(scene, world, &carry);
            }
        }
    }

    /// Asks for what is held to stand where it is.
    fn give(&mut self, scene: &Scene<'_>, world: &mut World, carry: &Carry) {
        match carry.act(scene.now, &world.stage) {
            Ok(None) => {}
            Ok(Some(what)) => self.gives(scene.now, world, carry, what),
            Err(why) => scene.now.wish(Wish::Warn(draw::capital(&why))),
        }
    }

    /// Asks for `what`, which stands `carry` where it is held until it is done.
    fn gives(&mut self, now: &Now<'_>, world: &mut World, carry: &Carry, what: Act) {
        world.hold(&carry.held(&world.stage));
        now.act(what, false);
        self.gave = true;
    }

    /// The primary button was pressed at `at`: it chooses, and a mark leads to what it is of.
    fn press(
        &mut self,
        scene: &Scene<'_>,
        world: &World,
        stood: &mut Stood,
        (at, held): (Pos2, Modifiers),
    ) {
        self.fixed = None;
        match self.met(scene, world, stood, at) {
            Met::Thing(n) => {
                let Some(item) = world.places.item(n) else {
                    return;
                };
                let mut all = vec![item];
                if held.command || held.shift {
                    let was = self.chosen.iter().copied().filter(|i| *i != item);
                    let was: Vec<ItemId> = was.collect();
                    if self.chosen.contains(&item) && !was.is_empty() {
                        all = was;
                    } else {
                        all.splice(0..0, was);
                    }
                }
                self.choose(scene.now, all);
            }
            Met::Count(block) => {
                stood.eye.over(&[block], scene.wide());
            }
            Met::Dungeon(block) => {
                stood.enter(block);
                self.brings = Some(Brings::All);
            }
            Met::Land(_) | Met::Other => {
                let kept = self.kept(scene.now, world);
                self.chosen = kept.into_iter().collect();
                self.fixed = self.of_files(scene, world, at);
            }
        }
    }

    /// The right button was pressed at `at`: on one of the things that are chosen it means all of
    /// them, on another thing that one.
    fn ask_what(&mut self, scene: &Scene<'_>, world: &World, stood: &Stood, at: Pos2) {
        let item = match self.met(scene, world, stood, at) {
            Met::Thing(n) => world.places.item(n),
            _ => None,
        };
        self.fixed = self.of_files(scene, world, at).filter(|_| item.is_none());
        let items = match item {
            None => Vec::new(),
            Some(item) if self.chosen.contains(&item) => {
                let others = self.chosen.iter().copied().filter(|i| *i != item);
                std::iter::once(item).chain(others).collect()
            }
            Some(item) => {
                self.choose(scene.now, vec![item]);
                vec![item]
            }
        };
        let class = item
            .or(scene.now.thing)
            .and_then(|i| class_item(scene.now, i));
        let on = ground(&world.stage, scene, at);
        let land = on.map(|(cell, at)| land_at(cell, at));
        let stand = on.map(|(cell, at)| {
            let at = [at.x, at.y, at.z].map(f64::from);
            let point = Point { cell, at };
            Stand {
                place: stands::place(point),
                name: stands::called(scene.names, point),
            }
        });
        self.pressed = Some(Pressed {
            items,
            class,
            stand,
            land,
        });
    }

    /// The keys ask for the menu: of what is chosen, beside where the first of it stands in the
    /// picture.
    fn ask_of_chosen(
        &mut self,
        ui: &Ui,
        r: &Response,
        scene: &Scene<'_>,
        world: &World,
        here: &[u32],
    ) {
        let spots = here
            .iter()
            .filter_map(|n| world.places.seen(*n, scene.month));
        let mut spots = spots.peekable();
        let land = spots.peek().map(|s| land_at(s.cell, s.frame.origin));
        let on = spots.filter_map(|s| scene.lens.project(super::places::stands(s)));
        let on = on.map(|p| scene.sheet.place(p));
        let mut on = on.filter(|p| scene.rect.contains(*p));
        let at = on.next().unwrap_or(scene.rect.center());
        menu::stands_at(
            ui.ctx(),
            r.id,
            Rect::from_center_size(at, Vec2::splat(REACH)),
        );
        // The one at the right is the one it is asked of.
        let items: Vec<ItemId> = self.chosen.iter().rev().copied().collect();
        let class =
            (items.first().copied().or(scene.now.thing)).and_then(|i| class_item(scene.now, i));
        self.pressed = Some(Pressed {
            items,
            class,
            stand: None,
            land,
        });
    }

    /// What the point `at` of the window shows of the world.
    pub(super) fn met(&self, scene: &Scene<'_>, world: &World, stood: &Stood, at: Pos2) -> Met {
        let sheet = &scene.sheet;
        if world.stage.is_imaginary() {
            let near = self.nearest(scene, world, stood, at);
            return near.map_or(Met::Other, Met::Thing);
        }
        // LINT-OK: a few points, and a thing's number here, which the view's was made of.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (reach, number) = ((REACH * sheet.density) as u32, |of: u64| (of >> 8) as u32);
        match world.stage.pick_near(sheet.pixel(at), reach) {
            Some(What::Thing(of)) => Met::Thing(number(of)),
            Some(What::Count { block }) => Met::Count(block),
            Some(What::Dungeon { block }) => Met::Dungeon(block),
            _ => {
                let land = scene.land.and_then(|land| {
                    let What::Ground { block } = world.stage.pick(sheet.pixel(at))?.what else {
                        return None;
                    };
                    land.did(block).map(|_| Met::Land(block))
                });
                land.unwrap_or(Met::Other)
            }
        }
    }

    /// What the data files stand at the point `at` of the window, when nothing of the world does.
    /// The walls of rooms are there for what stands in them, like the land.
    fn of_files(&self, scene: &Scene<'_>, world: &World, at: Pos2) -> Option<What> {
        let what = world.stage.pick(scene.sheet.pixel(at))?.what;
        let stands = matches!(
            what,
            What::Object { .. }
                | What::Building { .. }
                | What::Fixture { .. }
                | What::Growth { .. }
        );
        stands.then_some(what)
    }

    /// What stands nearest to the point `at` of the window, by where things stand alone.
    fn nearest(&self, scene: &Scene<'_>, world: &World, stood: &Stood, at: Pos2) -> Option<u32> {
        let at = scene.sheet.point(at);
        let reach = f64::from(REACH * 2.0 * scene.sheet.density);
        let all = self.shown(scene, world, stood);
        let near = all.filter_map(|(n, on)| {
            let far = scene.lens.project(on)?.distance(at);
            (far < reach).then_some((far, n))
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }

    /// Everything that shows between two corners of a box; only what stands out when a question is
    /// asked.
    fn boxed(
        &self,
        scene: &Scene<'_>,
        world: &World,
        stood: &Stood,
        from: Pos2,
        to: Pos2,
    ) -> Vec<u32> {
        let (sheet, rect) = (&scene.sheet, egui::Rect::from_two_pos(from, to));
        let [a, b] = [rect.min, rect.max].map(|p| sheet.pixel(p));
        let has = |n: &u32| self.found.get().is_none_or(|f| f.has(*n));
        let seen = world.stage.pick_box(a, b).into_iter();
        // LINT-OK: a thing's number here, which the view's was made of.
        #[allow(clippy::cast_possible_truncation)]
        let mut all: Vec<u32> = seen
            .filter_map(|w| match w {
                What::Thing(of) => Some((of >> 8) as u32),
                _ => None,
            })
            .collect();
        if world.stage.is_imaginary() {
            let on = |on: DVec3| scene.lens.project(on).map(|p| sheet.place(p));
            let there = self.shown(scene, world, stood);
            let there = there.filter(|(_, p)| on(*p).is_some_and(|p| rect.contains(p)));
            all.extend(there.map(|t| t.0));
        }
        all.dedup();
        all.retain(has);
        all
    }

    /// Everything that stands in the part of the world that is shown, by the marks that are
    /// turned on, and where.
    fn shown<'a>(
        &'a self,
        scene: &'a Scene<'_>,
        world: &'a World,
        stood: &'a Stood,
    ) -> impl Iterator<Item = (u32, DVec3)> + 'a {
        let places = &world.places;
        places.numbers().filter_map(move |n| {
            let spot = places.seen(n, scene.month)?;
            let there = stood.has(world, spot.cell);
            let layer = there.then(|| found::when(places, n, scene.month)).flatten();
            let shown = layer.and_then(Layer::of).map(|l| self.layers.0[l as usize]);
            shown?.then(|| (n, super::places::stands(spot)))
        })
    }

    /// The chosen things that stand in the month, and in the part of the world that is shown: what
    /// a hand can move.
    pub(super) fn here(&self, scene: &Scene<'_>, world: &World, stood: &Stood) -> Vec<u32> {
        let places = &world.places;
        let of = self.chosen.iter().filter_map(|i| places.of(*i));
        of.filter(|n| {
            let spot = places.seen(*n, scene.month);
            places.is_there(*n, scene.month) && spot.is_some_and(|s| stood.has(world, s.cell))
        })
        .collect()
    }

    /// Whether any of the things `all` is in the picture. A key changes what is chosen together, as
    /// a hand does, and nothing when none of it is seen.
    pub(super) fn sees(&self, scene: &Scene<'_>, world: &World, all: &[u32]) -> bool {
        all.iter().any(|n| {
            let spot = world.places.seen(*n, scene.month);
            let on = spot.and_then(|s| scene.lens.project(super::places::stands(s)));
            on.is_some_and(|p| scene.rect.expand(BEYOND).contains(scene.sheet.place(p)))
        })
    }

    /// What stays chosen when the rest is let go of: the thing at the right, when it stands
    /// somewhere.
    fn kept(&self, now: &Now<'_>, world: &World) -> Option<ItemId> {
        now.thing.filter(|t| world.places.of(*t).is_some())
    }

    /// Does what the keys say while the picture has the keyboard.
    pub(super) fn key(
        &mut self,
        ui: &Ui,
        r: &Response,
        scene: &Scene<'_>,
        world: &mut World,
        stood: &mut Stood,
    ) {
        const ARROWS: [Key; 4] = [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
        ];
        let mut steps: Vec<(Key, Modifiers)> = Vec::new();
        let mut down = false;
        // While a menu is open, the keys are the menu's.
        let has = r.has_focus() && !egui::Popup::is_any_open(ui.ctx());
        if has {
            let filter = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
                tab: false,
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
            ui.input_mut(|i| {
                i.events.retain(|e| match e {
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if ARROWS.contains(key) && !modifiers.alt => {
                        steps.push((*key, *modifiers));
                        false
                    }
                    _ => true,
                });
                down = ARROWS.iter().any(|k| i.key_down(*k));
            });
        }
        // It takes a key held over the map too, unless that is typed somewhere.
        let hears = has || r.hovered() && !ui.ctx().text_edit_focused();
        let before = hears && ui.input(|i| i.key_down(Key::L) && i.modifiers.is_none());
        if std::mem::replace(&mut self.before, before) != before {
            // The land of this frame is chosen already.
            ui.ctx().request_repaint();
        }
        let here = if has {
            self.here(scene, world, stood)
        } else {
            Vec::new()
        };
        let sees = self.fixed.is_none() && self.sees(scene, world, &here);
        for (key, held) in steps {
            if sees || self.keys.is_some() || self.put.is_some() {
                self.nudge(scene, world, stood, &here, (key, held));
            } else {
                let by = along(scene, stood, key) * (stood.eye.height * PART);
                stood.eye.pan(by, DVec3::ZERO);
            }
        }
        if !down {
            if let Some(carry) = self.keys.take().filter(Carry::is_moved) {
                self.give(scene, world, &carry);
            }
        }
        if !has {
            return;
        }
        let (none, ctrl) = (Modifiers::NONE, Modifiers::COMMAND);
        let pressed = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        if pressed(none, Key::Escape) {
            let held = !matches!(std::mem::take(&mut self.hand), Hand::Free);
            let keys = self.keys.take().is_some();
            if !held && !keys && self.put.take().is_none() {
                self.chosen = self.kept(scene.now, world).into_iter().collect();
                (self.fixed, self.spot) = (None, None);
            }
        }
        // Shift is held for some of these on some keyboards.
        let nearer = pressed(none, Key::Plus) || pressed(none, Key::Equals);
        let farther = pressed(none, Key::Minus);
        if nearer || farther {
            let by = if nearer { NEARER } else { -NEARER } * NOTCH_OF_WHEEL;
            let at = self.put.as_ref().and_then(|p| p.by);
            let at = held_at(
                &world.stage,
                scene,
                stood,
                at.unwrap_or(scene.rect.center()),
            );
            stood.eye.zoom(math::exp(by), at);
        }
        if self.put.is_some() {
            // With Shift it goes on with another.
            let more = pressed(Modifiers::SHIFT, Key::Enter);
            if more || pressed(none, Key::Enter) {
                self.put_down(scene, world, more);
            }
        }
        if ui.input(|i| i.modifiers.shift && i.key_pressed(Key::F10)) {
            self.ask_of_chosen(ui, r, scene, world, &here);
        }
        if pressed(none, Key::Delete) && sees {
            let all: Vec<ItemId> = here.iter().filter_map(|n| world.places.item(*n)).collect();
            Verb::TakeOut.does(scene.now, &all);
        }
        if pressed(ctrl, Key::D) && sees {
            self.again(scene, world, &here);
        }
        if pressed(none, Key::F) && !self.chosen.is_empty() {
            self.brings = Some(Brings::Things(self.chosen.clone()));
        }
        // Shift first: the other would take it too.
        let back = pressed(Modifiers::SHIFT, Key::N);
        if back || pressed(none, Key::N) {
            self.walk(scene, back);
        }
        if pressed(none, Key::Home) {
            self.brings = Some(Brings::All);
        }
        if pressed(none, Key::PageUp) {
            stood.step = stood.step.saturating_sub(1);
        }
        if pressed(none, Key::PageDown) {
            stood.step = (stood.step + 1).min(stood.steps(&scene.floors));
        }
    }

    /// An arrow key was pressed: what is chosen `here`, or what is about to be put down, moves a
    /// little.
    fn nudge(
        &mut self,
        scene: &Scene<'_>,
        world: &World,
        stood: &mut Stood,
        here: &[u32],
        (key, held): (Key, Modifiers),
    ) {
        let far = usize::from(held.shift);
        let (step, turn) = (STEP[far], TURN[far]);
        let turns = match key {
            Key::ArrowLeft => -turn,
            Key::ArrowRight => turn,
            _ => 0.0,
        };
        if let Some(put) = &mut self.put {
            if held.command {
                put.turn += turns;
                return;
            }
            let by = put.by.get_or_insert(scene.rect.center());
            let to = *by + ahead(key) * CARRY[far];
            if scene.rect.shrink(EDGE).contains(to) {
                *by = to;
            } else {
                let by = along(scene, stood, key) * (stood.eye.height * PART);
                stood.eye.pan(by, DVec3::ZERO);
            }
            return;
        }
        if self.keys.is_none() {
            self.keys = Carry::take(world, here, scene.month);
        }
        let Some(carry) = &mut self.keys else { return };
        if held.command {
            let up = match key {
                Key::ArrowUp => step,
                Key::ArrowDown => -step,
                _ => 0.0,
            };
            carry.turn += turns;
            carry.up += up;
            return;
        }
        let by = along(scene, stood, key) * step;
        carry.grounded &= !stood.eye.way.is_level();
        carry.by += by.truncate();
        carry.up += by.z;
    }

    /// Makes another of each of the things that are chosen `here`, a little beside them.
    fn again(&mut self, scene: &Scene<'_>, world: &World, here: &[u32]) {
        let Some(mut carry) = Carry::take(world, here, scene.month) else {
            return;
        };
        carry.by = scene.lens.right().truncate() * BESIDE;
        match carry.again(scene.now, &world.stage) {
            Ok(None) => {}
            Ok(Some((what, names))) => {
                scene.now.act(what, true);
                self.awaits = names;
            }
            Err(why) => scene.now.wish(Wish::Warn(draw::capital(&why))),
        }
    }

    /// Has the pointer carry one of what `item` is, or is one of, until it is put down.
    pub(super) fn begin_to_put(&mut self, now: &Now<'_>, item: ItemId) {
        let Some((class, title)) = class_item(now, item) else {
            return;
        };
        let Some(number) = class_of(&now.view(), class) else {
            return;
        };
        self.put = Some(Put {
            class: number,
            title,
            thing: super::places::one_like(now.picture, class, found::month(now.at)),
            turn: 0.0,
            by: None,
            carry: None,
        });
        self.takes = true;
    }

    /// Puts down what the pointer carries, and goes on carrying another of it when it is to.
    fn put_down(&mut self, scene: &Scene<'_>, world: &mut World, more: bool) {
        let Some(put) = self.put.take() else { return };
        if lacks_land(scene.now) {
            let words = "Can't place this: ".to_owned() + NO_LAND;
            scene.now.wish(Wish::Warn(words));
            return;
        }
        if let Some(carry) = &put.carry {
            match carry.put(scene.now, &world.stage, put.class) {
                Ok(what) => self.gives(scene.now, world, carry, what),
                Err(why) => scene.now.wish(Wish::Warn(draw::capital(&why))),
            }
        }
        if more {
            self.put = Some(put);
        }
    }

    /// Stands what is held where it is held. Whether it was let go of in this frame.
    pub(super) fn hold(&mut self, world: &mut World, given: bool) -> bool {
        let gave = std::mem::take(&mut self.gave);
        if gave || given {
            return gave;
        }
        let put = self.put.as_ref().and_then(|p| p.carry.as_ref());
        let held = match &self.hand {
            Hand::Move(c, _) | Hand::Turn(c, _) | Hand::Raise(c, _) => Some(c),
            _ => self.keys.as_ref().or(put),
        };
        let held = held.map_or_else(Vec::new, |c| c.held(&world.stage));
        world.hold(&held);
        false
    }

    /// The knob, or the arrow, of what is chosen is taken at `at`.
    pub(super) fn take_handle(
        &mut self,
        scene: &Scene<'_>,
        world: &World,
        stood: &Stood,
        turns: bool,
        at: Pos2,
    ) {
        let here = self.here(scene, world, stood);
        let Some(carry) = Carry::take(world, &here, scene.month) else {
            return;
        };
        let hand = if turns {
            aim(scene, &carry, at).map(|a| Hand::Turn(carry, a))
        } else {
            level(scene, &carry, at).map(|a| Hand::Raise(carry, a))
        };
        self.hand = hand.unwrap_or_default();
    }

    /// What was taken by the handle `r` moves with it, or is let go of.
    pub(super) fn pull(
        &mut self,
        r: &Response,
        scene: &Scene<'_>,
        world: &mut World,
        stood: &mut Stood,
        at: (Pos2, Modifiers),
    ) {
        if r.dragged() {
            self.drag(r, scene, world, stood, at);
        }
        if r.drag_stopped() {
            let hand = std::mem::take(&mut self.hand);
            self.let_go(hand, scene, world, stood, at.0);
        }
    }

    /// Where what is held or chosen is, to draw its handles around, and which way it looks.
    pub(super) fn handled(
        &self,
        scene: &Scene<'_>,
        world: &World,
        stood: &Stood,
    ) -> Option<(DVec3, f64)> {
        let held = match &self.hand {
            Hand::Move(c, _) | Hand::Turn(c, _) | Hand::Raise(c, _) => Some(c),
            Hand::Box(..) => return None,
            Hand::Free | Hand::Pan(_) | Hand::Orbit => self.keys.as_ref(),
        };
        if let Some(carry) = held {
            return Some((carry.center(), carry.heading()));
        }
        let here = self.here(scene, world, stood);
        let spots = here
            .iter()
            .filter_map(|n| world.places.seen(*n, scene.month));
        Carry::middle_of(spots)
    }
}

/// The class `item` is or is one of, with what it is called.
fn class_item(now: &Now<'_>, item: ItemId) -> Option<(ItemId, String)> {
    let view = now.view();
    let class = if now.schema().classes() == Some(view.kind_of(item)) {
        item
    } else {
        one_of(&view, item, now.look(item)?.month)?
    };
    Some((class, now.look(class)?.title.clone()))
}

/// The place of the world the pointer holds the picture by at `at`: what shows there, or how far
/// away the middle is.
fn held_at(stage: &Stage, scene: &Scene<'_>, stood: &Stood, at: Pos2) -> DVec3 {
    let eye = &stood.eye;
    if eye.way != Way::Free {
        return across(scene, stood, eye.center, at).unwrap_or(eye.center);
    }
    let point = scene.sheet.point(at);
    let on = stage
        .surface(point)
        .map(|h| lyceum_stage::world(h.cell, h.at))
        .or_else(|| across(scene, stood, eye.center, at));
    // Not beyond the hills: there a hair's breadth is a day's walk.
    on.filter(|on| on.distance(eye.center) < eye.height * 6.0)
        .unwrap_or(eye.center)
}

/// Where the line of the point `at` meets the plane through `on` that the picture moves along: the
/// one it shows straight on, or for a free eye the level one.
fn across(scene: &Scene<'_>, stood: &Stood, on: DVec3, at: Pos2) -> Option<DVec3> {
    let lens = stood.eye.lens(scene.size);
    let ray = lens.ray(scene.sheet.point(at));
    if stood.eye.way != Way::Free {
        return ray.meets(on, lens.ahead());
    }
    let to = ray.meets(on, DVec3::Z)?;
    (to.distance(on) < stood.eye.height * 6.0).then_some(to)
}

/// Where in the world the arrow `key` points: along the ground to the picture's top or beside it,
/// and up or down in a look along the ground.
fn along(scene: &Scene<'_>, stood: &Stood, key: Key) -> DVec3 {
    let up = if stood.eye.way.is_level() {
        DVec3::Z
    } else {
        let ahead = scene.lens.up() + scene.lens.ahead();
        ahead.with_z(0.0).normalize_or_zero()
    };
    match key {
        Key::ArrowLeft => -scene.lens.right(),
        Key::ArrowRight => scene.lens.right(),
        Key::ArrowUp => up,
        Key::ArrowDown => -up,
        _ => DVec3::ZERO,
    }
}

/// The same in the picture.
fn ahead(key: Key) -> Vec2 {
    match key {
        Key::ArrowLeft => Vec2::LEFT,
        Key::ArrowRight => Vec2::RIGHT,
        Key::ArrowUp => Vec2::UP,
        Key::ArrowDown => Vec2::DOWN,
        _ => Vec2::ZERO,
    }
}

/// The place of the world by which `carry` is moved with the pointer at `at`: on the ground, or
/// from a side in the plane it stands in.
fn grip(stage: &Stage, scene: &Scene<'_>, stood: &Stood, carry: &Carry, at: Pos2) -> DVec3 {
    let point = scene.sheet.point(at);
    let ray = scene.lens.ray(point);
    if stood.eye.way.is_level() {
        return ray
            .meets(carry.middle, scene.lens.ahead())
            .unwrap_or(carry.middle);
    }
    stage
        .surface(point)
        .map(|h| lyceum_stage::world(h.cell, h.at))
        .or_else(|| ray.meets(carry.middle, DVec3::Z))
        .unwrap_or(carry.center())
}

/// Where something put down with the pointer at `at` stands: its cell, and where in the meters of
/// its landblock.
fn down(
    stage: &Stage,
    scene: &Scene<'_>,
    stood: &Stood,
    at: Pos2,
) -> Option<(u32, dereth_primitives::Vec3)> {
    if let Some(on) = ground(stage, scene, at) {
        return Some(on);
    }
    let ray = scene.lens.ray(scene.sheet.point(at));
    let on = ray.meets(stood.eye.center, DVec3::Z)?;
    (stood.place == Place::Outdoors).then(|| outdoors(on))
}

/// The same, as far as there is something to stand on.
fn ground(stage: &Stage, scene: &Scene<'_>, at: Pos2) -> Option<(u32, dereth_primitives::Vec3)> {
    // On whatever is level there, a table say, and else on the ground behind it.
    let level = stage
        .pick(scene.sheet.pixel(at))
        .filter(|h| h.normal.z > 0.6);
    let level = level.filter(|h| {
        matches!(
            h.what,
            What::Ground { .. } | What::Room { .. } | What::Object { .. } | What::Fixture { .. }
        )
    });
    let hit = level.or_else(|| stage.surface(scene.sheet.point(at)))?;
    Some((hit.cell, hit.at))
}

/// The land around `at`, in the meters of the landblock `cell` is in.
fn land_at(cell: u32, at: dereth_primitives::Vec3) -> Land {
    Land {
        // LINT-OK: a cell's landblock is its high half.
        #[allow(clippy::cast_possible_truncation)]
        block: (cell >> 16) as u16,
        at: Some([at.x, at.y].map(f64::from)),
    }
}

/// The direction from the middle of `carry` to the pointer at `at`, in degrees clockwise from
/// north.
fn aim(scene: &Scene<'_>, carry: &Carry, at: Pos2) -> Option<f64> {
    let ray = scene.lens.ray(scene.sheet.point(at));
    let v = ray.meets(carry.center(), DVec3::Z)? - carry.center();
    (v.length() > 1e-6).then(|| math::atan2(v.x, v.y).to_degrees())
}

/// How high the pointer at `at` is on the upright line through the middle of `carry`.
fn level(scene: &Scene<'_>, carry: &Carry, at: Pos2) -> Option<f64> {
    let ray = scene.lens.ray(scene.sheet.point(at));
    let facing = scene.lens.ahead().with_z(0.0).normalize_or_zero();
    Some(ray.meets(carry.middle, facing)?.z)
}

impl Scene<'_> {
    /// How many times as wide as high the picture is.
    pub(super) fn wide(&self) -> f64 {
        f64::from(self.size[0]) / f64::from(self.size[1])
    }
}
