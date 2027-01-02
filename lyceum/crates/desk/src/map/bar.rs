//! The lines above and below the picture: what of the month is shown and from where, and what a
//! hand can do.

use egui::{
    vec2, Align, CornerRadius, Label, Layout, Rect, RichText, Sense, Ui, WidgetInfo, WidgetType,
};
use glam::DVec3;
use lyceum_annals::tell::{count, number};
use lyceum_stage::{landblock, Place, What};
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::{Icon, Mark};

use super::eye::{Stood, Way};
use super::found::{month, Layer};
use super::hand::Hand;
use super::places::Spot;
use super::sight::World;
use super::{Map, Scene};
use crate::draw;
use crate::panel::Now;
use crate::stands::coordinates;

/// How high a line over the picture is.
pub(super) const BAR: f32 = 30.0;

impl Layer {
    /// What a button says for it, and the mark of it.
    const fn words(self) -> (&'static str, Option<Mark>) {
        match self {
            Self::Old => ("Unchanged", None),
            Self::New => ("Added", Some(Mark::New)),
            Self::Changed => ("Changed", Some(Mark::Changed)),
            Self::Gone => ("Removed", Some(Mark::Gone)),
            Self::Later => ("Added later", Some(Mark::Later)),
        }
    }
}

impl Map {
    /// The line over the picture: how things stand to the month, each shown or not; and at the
    /// right from where it is looked at, and how much is cut away. That has a line of its own
    /// where one has no room for both.
    pub(super) fn bar(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        world: &World,
        stood: &mut Stood,
        (floors, at, land): (&[f64], u16, Option<usize>),
    ) {
        let look = Look::of(ui);
        let (first, second) = draw::cut(rect, BAR);
        let mut below = (second.height() > 0.0).then(|| {
            let mut below = draw::line(ui, second.shrink2(vec2(PAD, 2.0)));
            below.spacing_mut().item_spacing.x = 4.0;
            below
        });
        let mut line = draw::line(ui, first.shrink2(vec2(PAD, 2.0)));
        line.spacing_mut().item_spacing.x = 4.0;
        let ui = &mut line;
        let takes = &mut self.takes;
        let found = self.found.get();
        let slip = found.and_then(|f| f.slips.first());
        let why = self.read.as_ref().and_then(|r| r.1.as_ref());
        if let Some(why) = why.or(slip) {
            draw::say(ui, draw::capital(why), theme::text(), look.ask.ink);
        } else if let Some(found) = found {
            // Those of the month before aren't this one's.
            let is_here = self.found.key().is_some_and(|k| month(k.at) == at);
            let counts = match stood.place {
                Place::Outdoors => found.counts,
                Place::Dungeon(block) => found.within(&world.places, (block, at), Spot::is_inside),
            };
            for (i, (layer, n)) in Layer::ALL.into_iter().zip(counts).enumerate() {
                let (words, mark) = layer.words();
                let n = is_here.then_some(n);
                let r = draw::choice(ui, words, n, self.layers.0[i], mark)
                    .on_hover_text("Toggle visibility. Ctrl shows only this.");
                if r.clicked() {
                    *takes = true;
                    let mut alone = [false; Layer::ALL.len()];
                    alone[i] = true;
                    if !ui.input(|i| i.modifiers.command) {
                        self.layers.0[i] = !self.layers.0[i];
                    } else if self.layers.0 == alone {
                        self.layers = super::Layers::default();
                    } else {
                        self.layers.0 = alone;
                    }
                }
            }
            let land = land.filter(|n| *n > 0 && stood.place == Place::Outdoors);
            if let Some(n) = land {
                let r = draw::choice(ui, "Terrain", n, self.land, Some(Mark::Changed));
                let hint = "Highlight changed terrain, buildings and rooms. Hold L to compare \
                            with the previous month.";
                if r.on_hover_text(hint).clicked() {
                    *takes = true;
                    self.land = !self.land;
                    self.brings = self.land.then_some(super::Brings::Changed);
                    self.stop = None;
                }
            }
        } else {
            draw::weak(ui, "Loading…");
        }
        let wide = ui.min_rect().width();
        let ui = below.as_mut().unwrap_or(ui);
        let right = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let steps = stood.steps(floors);
            stood.step = stood.step.min(steps);
            let up = step(ui, Icon::Up, "Raise height limit", stood.step > 0);
            if up.on_hover_text("Raise height limit (Page Up)").clicked() && stood.step > 0 {
                stood.step -= 1;
                *takes = true;
            }
            let down = step(ui, Icon::Down, "Lower height limit", stood.step < steps);
            if down
                .on_hover_text("Lower height limit (Page Down)")
                .clicked()
                && stood.step < steps
            {
                stood.step += 1;
                *takes = true;
            }
            draw::weak(ui, stood.says(floors));
            ui.add_space(12.0);
            for way in Way::ALL.into_iter().rev() {
                let (words, hint) = way.words();
                let r = draw::way(ui, words, stood.eye.way == way);
                if r.on_hover_text(hint).clicked() {
                    *takes = true;
                    if stood.eye.way != way {
                        stood.eye.way = way;
                        stood.eye.center.z = middle(world, stood);
                    }
                }
            }
            ui.min_rect().width()
        });
        let wide = wide + right.inner + 2.0 * PAD + 12.0;
        if (self.wide > rect.width()) != (wide > rect.width()) {
            ui.ctx().request_repaint();
        }
        self.wide = wide;
    }

    /// The line under the picture: what a hand can do now, and where the pointer is.
    pub(super) fn foot(
        &self,
        ui: &mut Ui,
        rect: Rect,
        scene: &Scene<'_>,
        world: &World,
        stood: &Stood,
    ) {
        let look = Look::of(ui);
        let edge = egui::Stroke::new(1.0, look.line);
        ui.painter().hline(rect.x_range(), rect.min.y + 0.5, edge);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let at = pointer.filter(|p| scene.rect.contains(*p)).map(|p| {
            let point = scene.sheet.point(p);
            let on = world.stage.surface(point);
            on.map_or_else(
                || {
                    let ray = scene.lens.ray(point);
                    ray.meets(stood.eye.center, scene.lens.ahead())
                        .unwrap_or(stood.eye.center)
                },
                |h| lyceum_stage::world(h.cell, h.at),
            )
        });
        let mut ui = draw::line(ui, rect.shrink2(vec2(PAD + 2.0, 1.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(at) = at {
                let words = match stood.place {
                    Place::Outdoors => compass(at),
                    Place::Dungeon(block) => format!("{block:04X}, height {:.0} m", at.z),
                };
                draw::say(ui, words, theme::small(), look.weak);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let hint = self.hint(scene, world, stood);
                let hint = RichText::new(hint).font(theme::small()).color(look.weak);
                ui.add(Label::new(hint).selectable(false).truncate());
            });
        });
    }

    /// What a hand can do now.
    fn hint(&self, scene: &Scene<'_>, world: &World, stood: &Stood) -> String {
        if let Some(put) = &self.put {
            return format!(
                "Click: place {}, Shift+Click: place several, Arrows: move (Shift: faster), + / \
                 −: zoom, Ctrl+← / →: rotate, Enter: place, Esc: cancel",
                put.title
            );
        }
        match &self.hand {
            Hand::Move(..) | Hand::Turn(..) | Hand::Raise(..) => {
                return "Release to apply. Esc: cancel".to_owned();
            }
            Hand::Box(..) => return "Release to select everything in the box".to_owned(),
            Hand::Free | Hand::Pan(_) | Hand::Orbit => {}
        }
        if let Some(what) = self.fixed {
            return format!("{} from the DAT files. {}", named(what), fixed(scene.now));
        }
        if self.chosen.is_empty() {
            return "Click: select, Shift+Drag: select several, Drag: move the map, Wheel: zoom"
                .to_owned();
        }
        let here = self.here(scene, world, stood);
        let places = &world.places;
        let mut all = self.chosen.iter().filter_map(|i| places.of(*i));
        if !all.any(|n| places.is_there(n, scene.month)) {
            return format!(
                "The selection isn't placed in {}. Right-click for options.",
                scene.now.month(scene.now.at)
            );
        }
        if !self.sees(scene, world, &here) {
            return "Selection isn't visible. F: focus selection, Drag: move the map".to_owned();
        }
        let what = match self.chosen.len() - here.len() {
            0 if here.len() == 1 => "it".to_owned(),
            0 => format!("all {}", count(here.len(), "selected placement")),
            _ => format!("the {} placed here", number(here.len())),
        };
        format!(
            "Drag: move {what}, Arrows: nudge, Ctrl+Arrows: rotate and raise, Ctrl+D: duplicate, \
             Delete: remove"
        )
    }
}

/// Where what is of the client's files can be changed, which isn't here.
pub(super) fn fixed(now: &Now<'_>) -> &'static str {
    let annals = &now.world.annals;
    if now.edits_land() {
        "Right-click to edit the land here."
    } else if annals.own_land {
        "Not editable here. Change land and buildings with Edit Land & Dungeons."
    } else if annals.begun.is_some() {
        "Not editable in this month. Change land and buildings in an update of your own."
    } else {
        "Not editable here. Change land and buildings in a world of your own, with Edit Land & \
         Dungeons."
    }
}

/// What something of the client's files is.
const fn named(what: What) -> &'static str {
    match what {
        What::Building { .. } => "A building",
        What::Growth { .. } => "A plant or rock",
        _ => "An object",
    }
}

/// Where `at` is as the game says it, and its landblock.
fn compass(at: DVec3) -> String {
    let (block, _) = landblock(at);
    format!("{}  ·  {block:04X}", coordinates(at))
}

/// How high what is in the middle of the picture lies: the land, or a dungeon's middle.
fn middle(world: &World, stood: &Stood) -> f64 {
    let center = stood.eye.center;
    match stood.place {
        Place::Outdoors => {
            let ground = world.stage.ground(center.truncate());
            ground.map_or(center.z, |g| f64::from(g.0))
        }
        Place::Dungeon(block) => {
            let rooms = world.stage.dungeon(block);
            rooms.map_or(center.z, |(low, high)| (low.z + high.z) * 0.5)
        }
    }
}

/// A small button that goes one step.
fn step(ui: &mut Ui, icon: Icon, words: &str, can: bool) -> egui::Response {
    let look = Look::of(ui);
    let sense = if can { Sense::click() } else { Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(vec2(ROW, ROW + 2.0), sense);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, can, words));
    if can && r.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme::ROUND), look.hover);
    }
    draw::keys_at(ui, &r);
    let ink = if can { look.text } else { look.faint };
    icon.paint(ui.painter(), rect.center(), 12.0, ink);
    r
}
