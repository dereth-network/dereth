//! What the places of the land are called, written over the map: a few of them from far, and more
//! the nearer one comes. And where characters start, for who asks for that.

use std::sync::Arc;

use dereth_assets::tables::{world_start_area, SpellBase};
use dereth_primitives::Vec3;
use egui::{
    vec2, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Ui, Vec2, WidgetInfo, WidgetType,
};
use glam::DVec3;
use lyceum_annals::{Atlas, ItemId, Read, Site};
use lyceum_stage::{world, Cut, Lens, Place};
use lyceum_widgets::theme::{self, DARK};

use super::eye::Stood;
use super::Scene;
use crate::doer::Picture;
use crate::files::{here, spells, Here};
use crate::job::Slot;
use crate::panel::Now;
use crate::starts::{Spot, Starts};

/// The room a name has for itself, beyond its own words: across and up.
const AROUND: Vec2 = vec2(60.0, 34.0);
/// The same of the name of a place where characters start, each of which is asked for; and how many
/// of them are one over the other at most.
const CLOSE: Vec2 = vec2(6.0, 16.0);
const ROWS: u8 = 6;
/// About how wide a letter of a name is, to know whether there is room for one before it is set.
const LETTER: f32 = 6.4;
/// How far over a place its name stands, and how large the point is that marks it.
const OVER: f32 = 5.0;
const POINT: f32 = 2.0;
/// The same of a spot where characters start.
const START: f32 = 3.5;
/// How far around a point that the map was led to its ring is.
const RING: f32 = 12.0;
/// How dark the edge of what is written is.
const EDGE: u8 = 130;
/// How large something at a place is in the picture at least, beside something in its middle, for
/// its name to be told: what lies far behind has none.
const FAR: f64 = 0.35;

/// The places of the month that have names, as far as it is known.
#[derive(Debug, Default)]
pub(super) struct Names {
    atlas: Slot<(usize, u64, Option<Here>, u64), Atlas>,
    /// The last picture in which what leads somewhere was changed, by its number.
    since: u64,
}

impl Names {
    /// The changes are others now.
    pub fn follow(&mut self, picture: &Picture, touched: &[ItemId]) {
        let view = picture.view();
        let schema = &view.annals.schema;
        if (touched.iter()).any(|i| Atlas::hears(schema, view.kind_of(*i))) {
            self.since = picture.revision;
        }
    }

    /// The places of the month that is worked in, once they are known: the last known ones of it
    /// until a change is taken in.
    pub fn get(&mut self, now: &Now<'_>) -> Option<&Atlas> {
        let files = now.files.months(now);
        // Which spells lead somewhere the month's files say, so they are waited for.
        if files.is_some() || !now.files.are_given() {
            let files_here = files.as_ref().map(|m| here(m, now.at));
            let key = (now.at, self.since, files_here, now.world.land());
            let picture = Arc::clone(now.picture);
            self.atlas.want(now.jobs, &key, move || {
                let month = files.and_then(|m| m.nearest(key.0).ok());
                let sort = |(id, s): (u32, SpellBase)| (id.into(), s.meta_spell_type.into());
                let sorts = month.map(|(m, _)| spells(&m).into_iter().map(sort).collect());
                Atlas::of(&picture.view(), key.0, &sorts.unwrap_or_default())
            });
        }
        let there = self.has(now.at);
        self.atlas.get().filter(|_| there)
    }

    /// Whether those of the month at `at` are known.
    pub fn has(&self, at: usize) -> bool {
        self.atlas.key().is_some_and(|k| k.0 == at)
    }
}

/// Writes over the picture what is where: what matters most first, and the rest where there is
/// room.
pub(super) struct Pen<'a> {
    ui: &'a Ui,
    scene: &'a Scene<'a>,
    lens: &'a Lens,
    place: Place,
    cut: Cut,
    /// How many of the picture's points a meter has in its middle.
    middle: f64,
    taken: Vec<Rect>,
}

impl<'a> Pen<'a> {
    /// For the picture of `scene`, as `lens` sees it.
    pub fn new(ui: &'a Ui, scene: &'a Scene<'a>, lens: &'a Lens, stood: &Stood) -> Self {
        Self {
            ui,
            scene,
            lens,
            place: stood.place,
            cut: stood.cut(&scene.floors),
            middle: lens.points_a_meter(stood.eye.center),
            taken: Vec::new(),
        }
    }

    /// Where in the window the picture shows `at`, unless that is cut off or far behind.
    pub fn on(&self, at: DVec3) -> Option<Pos2> {
        let is_cut = at.cmplt(self.cut.low).any() || at.cmpgt(self.cut.high).any();
        if is_cut || self.lens.points_a_meter(at) < self.middle * FAR {
            return None;
        }
        Some(self.scene.sheet.place(self.lens.project(at)?))
    }

    /// Marks `on` with a point `size` large.
    fn mark(&self, on: Pos2, size: f32, ink: Color32) {
        let edge = Stroke::new(1.0, Color32::from_black_alpha(EDGE));
        self.ui.painter().circle(on, size, ink, edge);
    }

    /// Writes `name` over the point `on`, when the picture has room for it with so much `around`
    /// it. Where it is.
    fn write(&mut self, on: Pos2, name: &str, ink: Color32, around: Vec2) -> Option<Rect> {
        // LINT-OK: the letters of a name.
        #[allow(clippy::cast_precision_loss)]
        let wide = name.chars().count() as f32 * LETTER;
        let room = Rect::from_center_size(on, vec2(wide, 0.0) + around);
        if !self.scene.rect.intersects(room) || self.taken.iter().any(|t| t.intersects(room)) {
            return None;
        }
        self.taken.push(room);
        let painter = self.ui.painter();
        let words = painter.layout_no_wrap(name.to_owned(), theme::small_bold(), ink);
        let place = Align2::CENTER_BOTTOM.anchor_size(on - vec2(0.0, OVER), words.size());
        // The ground is of any color: what is written on it has a dark edge.
        let edge = Color32::from_black_alpha(EDGE);
        for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)] {
            let to = place.min + vec2(x, y);
            painter.galley_with_override_text_color(to, Arc::clone(&words), edge);
        }
        painter.galley(place.min, words, ink);
        Some(place)
    }

    /// Names the places of the month.
    pub fn places(&mut self) {
        let Some(atlas) = self.scene.names.filter(|_| self.place == Place::Outdoors) else {
            return;
        };
        let is = |s: &&Site| !s.is_inside() && world_start_area(&s.name).is_none();
        for site in atlas.sites().iter().filter(is) {
            let at = world(site.cell, Vec3::ZERO) + DVec3::from_array(site.at);
            let Some(on) = self.on(at) else { continue };
            if let Some(place) = self.write(on, &site.name, DARK.text, AROUND) {
                self.mark(on, POINT, DARK.text);
                if self.scene.rect.contains_rect(place) {
                    super::over::label(self.ui, place, &site.name);
                }
            }
        }
    }

    /// Marks the point `at` with a ring, so that it is found among what stands there, and names it.
    pub fn point(&mut self, at: DVec3, name: &str) {
        let Some(on) = self.on(at) else { return };
        self.mark(on, POINT, DARK.accent);
        let painter = self.ui.painter();
        for (wide, ink) in [(4.0, Color32::from_black_alpha(EDGE)), (2.0, DARK.accent)] {
            painter.circle_stroke(on, RING, Stroke::new(wide, ink));
        }
        if let Some(place) = self.write(on - vec2(0.0, RING), name, DARK.accent, CLOSE) {
            super::over::label(self.ui, place, name);
        }
    }

    /// Marks where characters start, and names it. The spot that was pressed.
    pub fn starts(&mut self, starts: &Starts) -> Option<Spot> {
        let mut pressed = None;
        for area in &starts.areas {
            let mut on = Vec::new();
            for spot in &area.spots {
                let at = match self.place {
                    // From the land, what is in a dungeon is where the dungeon's own mark is.
                    Place::Outdoors if spot.is_inside() => {
                        world(spot.cell & 0xFFFF_0000, Vec3::new(96.0, 96.0, 0.0))
                    }
                    Place::Outdoors => spot.at,
                    Place::Dungeon(block) if spot.is_inside() && spot.block() == block => spot.at,
                    Place::Dungeon(_) => continue,
                };
                on.extend(self.on(at).map(|on| (on, spot)));
            }
            for (at, _) in &on {
                self.mark(*at, START, DARK.accent);
            }
            // One of them has the name; where several are close, the names are one over the other.
            let rows = (0..ROWS).flat_map(|row| on.iter().map(move |o| (row, o)));
            let mut named = rows.filter_map(|(row, (at, spot))| {
                let at = *at - vec2(0.0, f32::from(row) * CLOSE.y);
                let place = self.write(at, &area.name, DARK.accent, CLOSE)?;
                Some((place, *spot))
            });
            let Some((place, spot)) = named.next() else {
                continue;
            };
            let r = self.ui.interact(
                place,
                self.ui.id().with(("start", &area.name)),
                Sense::CLICK,
            );
            let words = format!("Starting location: {}", area.name);
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &words));
            let r = r.on_hover_text(match spot.is_inside() {
                true => format!("{words}. Click to enter."),
                false => format!("{words}. Click to zoom in."),
            });
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                pressed = Some(*spot);
            }
        }
        pressed
    }
}
