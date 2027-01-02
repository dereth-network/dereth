//! The map: everything that stands in the month being worked in, seen from above or from any side.
//!
//! It is the list's question seen in the world: what the question finds stands out, and whatever
//! stands as one of the classes it finds; the rest is faint. What the month did shows in the colors
//! of its marks, and each can be turned off.
//!
//! All maps of the window share one view of the world ([`sight::Sight`]), which is made beside the
//! window when the first of them is shown. From then on another month is another number, and a
//! change moves what it touches. A map itself is only a question and a place to look from.

mod bar;
mod carry;
pub(crate) mod changed;
pub(crate) mod eye;
mod far;
pub(crate) mod found;
mod ground;
mod hand;
mod names;
mod over;
mod places;
pub(crate) mod sight;
mod ways;

use std::sync::Arc;

use dereth_primitives::Vec3;
use egui::{
    pos2, vec2, Align2, CornerRadius, Pos2, Rect, Sense, TextureId, Ui, Vec2, WidgetInfo,
    WidgetType,
};
use glam::DVec3;
use lyceum_annals::ask::{Ask, Is};
use lyceum_annals::stands::Point;
use lyceum_annals::tell::{count, number};
use lyceum_annals::{Atlas, ItemId, Read};
use lyceum_stage::{KindLook, Lens, Paint, Place, What, When, WhenLook};
use lyceum_widgets::menu;
use lyceum_widgets::theme::{self, DARK};

use crate::draw;
use crate::job::Slot;
use crate::offers;
use crate::page::nothing::Help;
use crate::page::Asked;
use crate::panel::{Now, Wish};
use crate::starts::Starts;
use changed::Changed;
use eye::{Sheet, Stood};
use far::Far;
use found::{month, Found, Key, Layer, Reach};
use ground::Ground;
use hand::{Hand, Pressed, Put};
use sight::{Go, Sight, World};

/// How many things a change may touch for the map to ask again of these alone, in the frame that
/// shows it.
const FEW: usize = 1_000;

/// A map, and where a person stands in it.
#[derive(Debug, Default)]
pub(crate) struct Map {
    pub asked: Asked,
    /// The question that was read last, and why it can't be one.
    read: Option<(String, Option<String>)>,
    /// The last question that could be.
    ask: Arc<Ask>,
    /// The month and the picture it was asked of.
    of: Option<(usize, u64)>,
    found: Slot<Key, Found>,
    /// Where it is looked at; nothing until it is first shown.
    stood: Option<Stood>,
    layers: Layers,
    /// How wide all of the line over the picture was last.
    wide: f32,
    /// The land the month changed is what is meant: the rest is gray.
    land: bool,
    /// The place of it one went to last, and the month that was in.
    stop: Option<(usize, usize)>,
    /// Where characters start is marked.
    starts: bool,
    /// The land is to be shown as the month before had it, for as long as a key is held.
    before: bool,
    /// What of the data files' own was pressed last: no hand moves it, and the keys are not for
    /// what was chosen before it.
    fixed: Option<What>,
    /// What is to be brought into the picture once it is known where it is.
    brings: Option<Brings>,
    /// The point it was led to last, and what that is called: marked until it is led elsewhere or
    /// something is chosen.
    spot: Option<(Point, String)>,
    /// The things chosen here: what a drag moves and a key does something to. The thing at the
    /// right is one of them when it stands somewhere.
    chosen: Vec<ItemId>,
    /// The thing at the right when the map last looked.
    knows: Option<ItemId>,
    /// New things that are to be chosen once they are there.
    awaits: Vec<String>,
    hand: Hand,
    /// Where the pointer was pressed that holds something, and whether it is there still.
    took: (Pos2, bool),
    /// What the arrow keys move until they are let go of.
    keys: Option<carry::Carry>,
    put: Option<Put>,
    /// What the right button was pressed on.
    pressed: Option<Pressed>,
    /// What the pointer is on: where it was when that was asked, and how many pictures of the
    /// world there had been.
    on: Option<((Pos2, u64), hand::Met)>,
    tag: Option<over::Tag>,
    /// What a thing spawns in a month of a picture: the one the pointer is on.
    spawns: Slot<(ItemId, usize, u64), Option<String>>,
    /// The person is done typing the question: the name of a place leads there.
    asks: bool,
    /// What was pressed around the picture has no use for the keys: they are the picture's.
    takes: bool,
    /// What was held was let go of in this frame.
    gave: bool,
    help: Help,
}

/// Which of the month's marks are shown, in the order of [`Layer::ALL`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layers([bool; Layer::ALL.len()]);

impl Default for Layers {
    /// What stands in the month, and what it took out.
    fn default() -> Self {
        Self(Layer::ALL.map(|l| l != Layer::Later))
    }
}

/// Something to be brought into the picture.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Brings {
    /// What the question finds.
    Found,
    Things(Vec<ItemId>),
    /// These landblocks.
    Land(Vec<u16>),
    /// The land the month changed.
    Changed,
    /// The rooms of this landblock, or its land when they are a house's.
    Rooms(u16),
    /// Every place where characters start.
    Starts,
    /// The point that is marked.
    Spot,
    /// The whole island, or all rooms of the dungeon that is shown.
    All,
}

/// The picture a frame is laid out over.
struct Scene<'a> {
    now: &'a Now<'a>,
    sheet: Sheet,
    rect: Rect,
    size: [u32; 2],
    lens: Lens,
    month: u16,
    /// How high the floors of the dungeon that is shown lie.
    floors: Vec<f64>,
    /// How many rooms it says it has, and how many of them the files lack, when they lack any or
    /// there are none.
    lacks: Option<(u32, u32)>,
    /// What the places of the month are called, once that is known.
    names: Option<&'a Atlas>,
    /// Where its characters start, when that is shown and was looked up.
    starts: Option<Option<&'a Starts>>,
    /// The land the month changed, when that is what is meant and it is known.
    land: Option<&'a Changed>,
    /// Whether nothing is so of what is asked, once that is known: what helps with it lies over
    /// the picture and has the keys before it.
    helps: Option<bool>,
}

impl Scene<'_> {
    /// What a person reads of the rooms of the landblock `block`.
    fn dungeon(&self, block: u16) -> String {
        match self.names.and_then(|n| n.beneath(block)) {
            Some(site) => format!("{} ({block:04X})", site.name),
            None => format!("Dungeon {block:04X}"),
        }
    }
}

impl Map {
    pub fn new(asked: Asked) -> Self {
        let any = !asked.text.trim().is_empty() || asked.among.is_some();
        Self {
            brings: any.then_some(Brings::Found),
            asked,
            ..Self::default()
        }
    }

    /// What a person reads of what is asked.
    pub fn title(&self, now: &Now<'_>) -> String {
        let schema = now.schema();
        let mut said: Vec<String> = Vec::new();
        said.extend(self.asked.among.iter().map(|a| a.title.clone()));
        said.extend(Some(self.ask.said(schema)).filter(|s| !s.is_empty()));
        if said.is_empty() {
            "Map".to_owned()
        } else {
            format!("Map: {}", said.join(", "))
        }
    }

    /// Asks the question again, of the world with the changes that were made since.
    pub fn ask_again(&mut self) {
        self.of = None;
    }

    /// The person is done typing the question: what is found is brought into the picture.
    pub fn asked_for(&mut self) {
        self.asks = true;
        self.brings = Some(Brings::Found);
    }

    /// Asks for what stands in the place whose name was typed and nothing else, once it is known
    /// what places there are.
    fn name(&mut self, atlas: Option<&Atlas>) {
        let Some(atlas) = atlas.filter(|_| self.asks) else {
            return;
        };
        self.asks = false;
        // One in quotes is asked for as words.
        let words = Some(&self.asked.text).filter(|t| !t.contains('"'));
        if let Some(site) = words.and_then(|t| atlas.called(t)) {
            self.asked.text = site.asks();
        }
    }

    /// Reads the question when it is another.
    fn read(&mut self, now: &Now<'_>) {
        if self.read.as_ref().is_some_and(|r| r.0 == self.asked.text) {
            return;
        }
        let why = match Ask::read(&self.asked.text, now.schema()) {
            Ok(ask) => {
                // What only says where leads there.
                let all = &ask.terms;
                if !all.is_empty() && all.iter().all(|t| !t.not && matches!(t.is, Is::In(_))) {
                    (self.spot, self.brings) = (None, Some(Brings::Found));
                }
                self.ask = Arc::new(ask);
                self.of = None;
                None
            }
            Err(why) => Some(why),
        };
        self.read = Some((self.asked.text.clone(), why));
    }

    /// Asks the question where there is no answer yet, and has the last one follow the changes
    /// that were made since. Whether the answer is to the question as it stands.
    fn follow(&mut self, now: &Now<'_>, world: &World) -> bool {
        let of = match self.of {
            Some((at, of)) if at == now.at => of,
            _ => world.picture.revision,
        };
        self.of = Some((now.at, of));
        let key = Key {
            ask: Arc::clone(&self.ask),
            among: self.asked.among.clone(),
            at: now.at,
            of,
        };
        let was = self.found.key().cloned();
        let (picture, places) = (Arc::clone(&world.picture), world.places.clone());
        let k = key.clone();
        let job = move || Found::of(&picture, &places, &k);
        let new = self.found.want(now.jobs, &key, job);
        let (Some(k), Some(found)) = (self.found.key().cloned(), self.found.get_mut()) else {
            return false;
        };
        if new && !was.is_some_and(|w| w.asks(&k)) {
            // What is only there later is what was asked for, then.
            let here = Layer::ALL.iter().zip(self.layers.0).zip(found.counts);
            let shown: usize = here.map(|((_, on), n)| if on { n } else { 0 }).sum();
            if shown == 0 && found.all() > 0 {
                self.layers.0[Layer::Later as usize] = true;
            }
        }
        let view = world.picture.view();
        let is_class = |i: &ItemId| Some(view.kind_of(*i)) == now.schema().classes();
        while found.of != world.picture.revision {
            let heard = world.heard.iter().position(|h| h.from == found.of);
            let Some((i, h)) = heard.map(|i| (i, &world.heard[i])) else {
                self.of = None;
                break;
            };
            // Who may stand out for a class is asked of the whole world.
            let many = h.touched.len() > FEW;
            if many || (!k.is_open() && h.touched.iter().any(is_class)) {
                self.of = None;
                break;
            }
            let after = world.heard.get(i + 1).map_or(&world.places, |n| &n.was);
            let places = (&h.was, after);
            found.follow(&world.picture, places, &k, &h.touched, &h.moved);
            found.of = h.to;
        }
        k == key
    }

    /// Whether nothing the question finds stands anywhere, whenever. One that only says where leads
    /// there all the same.
    fn finds_nothing(&self) -> bool {
        self.ask.anywhere().is_some() && self.found.get().is_some_and(|f| f.all() == 0)
    }

    /// How high the line over the picture is, or the two lines when one hasn't the room.
    fn high(&self, width: f32) -> f32 {
        match self.wide > width {
            true => 2.0 * bar::BAR,
            false => bar::BAR,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        self.name(now.sight.borrow_mut().atlas(now));
        self.read(now);
        let (bar, rest) = draw::cut(ui.max_rect(), self.high(ui.max_rect().width()));
        let (picture, foot) = draw::cut(rest, rest.height() - 24.0);
        let shown = {
            let mut sight = now.sight.borrow_mut();
            self.picture(ui, now, &mut sight, (bar, picture, foot))
        };
        let Some(r) = shown else { return };
        // What a menu does may ask for the map again, so it is shown when nobody holds the view.
        if let Some(pressed) = &self.pressed {
            menu::on(&r, |ui| pressed.menu(ui, now));
        }
    }

    /// Lays out the picture with what is around it, and does what the hand does in it.
    fn picture(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        sight: &mut Sight,
        (bar, picture, foot): (Rect, Rect, Rect),
    ) -> Option<egui::Response> {
        let (broken, given) = (sight.is_broken(), sight.is_given());
        let (go, put) = sight.asked_for();
        let last = sight.last;
        if go.is_some() {
            self.spot = None;
        }
        match go {
            None => {}
            Some(Go::Spot(point, name)) => {
                (self.spot, self.brings) = (Some((point, name)), Some(Brings::Spot));
            }
            Some(Go::Things(items)) => self.brings = Some(Brings::Things(items)),
            Some(Go::Land(blocks)) => {
                (self.land, self.stop) = (true, None);
                self.brings = Some(Brings::Land(blocks));
            }
            Some(Go::Rooms(block)) => {
                (self.land, self.stop) = (true, None);
                self.brings = Some(Brings::Rooms(block));
            }
            Some(Go::Starts) => {
                self.starts = true;
                self.brings = Some(Brings::Starts);
            }
        }
        if let Some(item) = put {
            self.begin_to_put(now, item);
        }
        let density = ui.ctx().pixels_per_point();
        let corner = (picture.min.to_vec2() * density).round() / density;
        let size = ((picture.max.to_vec2() - corner) * density).floor();
        // LINT-OK: a picture's size in points.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let size = [size.x, size.y].map(|v| v.max(1.0) as u32);
        let sheet = Sheet {
            corner: corner.to_pos2(),
            density,
        };
        let shown = sight.show(ui.ctx(), now, (self.before, self.starts));
        let Some(shown) = shown else {
            wait(ui, picture, &sight.far(), broken);
            return None;
        };
        let (world, ground, texture) = (shown.world, shown.ground, shown.texture);
        let current = self.follow(now, world);
        // A place that is called so is led to, whatever isn't.
        let is_place = shown
            .names
            .is_some_and(|a| offers::leads(a, &self.asked.text));
        let helps = current.then(|| self.finds_nothing() && !is_place);
        world.stand_out(self.found.get().and_then(|f| f.out.as_ref()));
        self.sync(now, world);
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a picture's size in points.
        let wide = f64::from(size[0] as f32 / size[1] as f32);
        let mut stood = self.stood.or(last).unwrap_or_else(|| Stood::new(wide));
        if let (Some(Brings::Starts), Some(starts)) = (&self.brings, shown.starts) {
            self.brings = starts.map(|s| Brings::Land(s.land()));
        }
        let land = (&mut *ground, shown.names);
        self.bring(now, world, land, current, &mut stood, wide);
        let floors = match stood.place {
            Place::Outdoors => Vec::new(),
            Place::Dungeon(block) => world.stage.floors(block).to_vec(),
        };
        let lacks = match stood.place {
            Place::Outdoors => None,
            Place::Dungeon(block) => ground.rooms(now, block).filter(|r| r.1 > 0 || r.0 == 0),
        };
        ground.mark(now, self.land, &mut world.stage);
        let land = ground.changed(now).map(|c| c.blocks.len());
        self.bar(ui, bar, world, &mut stood, (&floors, month(now.at), land));
        let scene = Scene {
            now,
            sheet,
            rect: picture,
            size,
            lens: stood.eye.lens(size),
            month: month(now.at),
            floors,
            lacks,
            names: shown.names,
            starts: shown.starts,
            land: ground.changed(now).filter(|_| self.land),
            helps,
        };
        let r = self.lay(ui, &scene, world, texture, &mut stood);
        if helps == Some(true) {
            let place = picture.shrink(2.0 * theme::PAD);
            if let Some(text) = self.help.show(ui, place, now, &self.asked) {
                self.asked.text = text;
                self.brings = Some(Brings::Found);
            }
        }
        world.point_out(self.fixed);
        self.foot(ui, foot, &scene, world, &stood);
        if let Some(act) = shown.says.and_then(|says| over::land(ui, picture, &says)) {
            act.does(now, now.at);
        }
        let gave = self.hold(world, given);
        let look = self.look(now, &stood, &scene);
        self.stood = Some(stood);
        sight.last = Some(stood);
        if gave {
            sight.give();
        }
        sight.want(look, size, self.chosen.clone(), self.on.is_some());
        Some(r)
    }

    /// The picture itself, with what lies over it.
    fn lay(
        &mut self,
        ui: &mut Ui,
        scene: &Scene<'_>,
        world: &mut World,
        texture: TextureId,
        stood: &mut Stood,
    ) -> egui::Response {
        let mut ui = draw::area(ui, scene.rect);
        let id = ui.id().with("picture");
        let r = ui.interact(scene.rect, id, Sense::click_and_drag());
        match scene.helps {
            None => scene.now.hands.first_comes(),
            Some(false) => scene.now.hands.first(r.id),
            Some(true) => {}
        }
        if std::mem::take(&mut self.takes) {
            r.request_focus();
        }
        self.point(&ui, &r, scene, world, stood);
        self.key(&ui, &r, scene, world, stood);
        self.carry(scene, world, stood);
        // LINT-OK: a picture's size in points.
        #[allow(clippy::cast_precision_loss)]
        let size = vec2(scene.size[0] as f32, scene.size[1] as f32) / scene.sheet.density;
        let place = Rect::from_min_size(scene.sheet.corner, size);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter()
            .image(texture, place, whole, egui::Color32::WHITE);
        self.over(&mut ui, &r, scene, world, stood);
        r.widget_info(|| WidgetInfo {
            current_text_value: self.tag.as_ref().map(over::Tag::said),
            ..WidgetInfo::labeled(WidgetType::Image, true, "World map")
        });
        r
    }

    /// Takes in what became chosen elsewhere: what the form shows is chosen here when it stands
    /// somewhere, and new things that were waited for are.
    fn sync(&mut self, now: &Now<'_>, world: &World) {
        let view = now.view();
        self.chosen.retain(|i| view.knows(*i));
        if !self.awaits.is_empty() {
            let new: Vec<ItemId> = self.awaits.iter().filter_map(|n| view.item(n)).collect();
            if new.len() == self.awaits.len() {
                self.awaits.clear();
                self.choose(now, new);
            }
        }
        if now.thing != self.knows {
            (self.knows, self.fixed) = (now.thing, None);
            let there = now.thing.filter(|t| !self.chosen.contains(t));
            if let Some(item) = there {
                let stands = world.places.of(item).is_some();
                self.chosen = if stands { vec![item] } else { Vec::new() };
            }
        }
    }

    /// Chooses `items`, and shows the last of them at the right.
    fn choose(&mut self, now: &Now<'_>, items: Vec<ItemId>) {
        if let Some(item) = items.last().copied() {
            self.knows = Some(item);
            if now.thing != Some(item) {
                now.wish(Wish::Choose(item));
            }
        }
        (self.chosen, self.fixed, self.spot) = (items, None, None);
    }

    /// Brings what was asked for into the picture, once it is known where that is.
    fn bring(
        &mut self,
        now: &Now<'_>,
        world: &World,
        (ground, names): (&mut Ground, Option<&Atlas>),
        current: bool,
        stood: &mut Stood,
        wide: f64,
    ) {
        let at = month(now.at);
        let reach = match &self.brings {
            None | Some(Brings::Starts) => return,
            Some(Brings::All) => {
                match stood.place {
                    Place::Outdoors => stood.eye.whole(wide),
                    Place::Dungeon(block) => {
                        // Until its rooms are read it is where it was.
                        let Some((low, high)) = world.stage.dungeon(block) else {
                            return;
                        };
                        stood.eye.frame(low, high, wide);
                    }
                }
                self.brings = None;
                return;
            }
            Some(Brings::Changed) => {
                let land = ground.changed(now).map(|c| c.blocks.clone());
                self.brings = land.map(Brings::Land);
                return self.bring(now, world, (ground, names), current, stood, wide);
            }
            Some(Brings::Rooms(block)) => {
                let block = *block;
                let Some(deep) = ground.is_dungeon(now, &world.stage, block) else {
                    return;
                };
                self.brings = Some(if deep {
                    stood.enter(block);
                    Brings::All
                } else {
                    Brings::Land(vec![block])
                });
                return self.bring(now, world, (ground, names), current, stood, wide);
            }
            Some(Brings::Land(blocks)) => {
                stood.leave();
                stood.eye.over(blocks, wide);
                self.brings = None;
                return;
            }
            Some(Brings::Spot) => {
                let Some((point, _)) = &self.spot else {
                    self.brings = None;
                    return;
                };
                if point.is_inside() && world.stage.busy() {
                    // Which rooms are a house's isn't known before all is read.
                    return;
                }
                if point.is_inside() && !world.stage.is_housed(point.cell) {
                    stood.enter(point.block());
                    // On whichever floor it is.
                    stood.step = 0;
                } else {
                    stood.leave();
                }
                let at = place_of(*point);
                stood.eye.frame(at, at, wide);
                self.brings = None;
                return;
            }
            Some(Brings::Found) => match self.found.get().filter(|_| current) {
                None => return,
                Some(found) => match &found.land {
                    // Where nothing stands there is a place to see all the same.
                    Some(area) if found.all() == 0 => {
                        let all: Vec<u16> = area.blocks.union(&area.rooms).copied().collect();
                        let deep = match all[..] {
                            [_] if area.blocks.is_empty() => true,
                            // Its number alone doesn't say whether it is a dungeon.
                            [block] if names.is_some_and(|n| n.is_open(block)) => false,
                            [block] if names.is_some_and(|n| n.beneath(block).is_some()) => true,
                            [block] => match ground.is_dungeon(now, &world.stage, block) {
                                Some(is) => is,
                                None => return,
                            },
                            _ => false,
                        };
                        self.brings = Some(match all.first() {
                            Some(block) if deep => {
                                stood.enter(*block);
                                Brings::All
                            }
                            _ => Brings::Land(all),
                        });
                        return self.bring(now, world, (ground, names), current, stood, wide);
                    }
                    _ => found.reach.clone(),
                },
            },
            Some(Brings::Things(items)) => {
                let (items, places) = (items.clone(), &world.places);
                let all: Vec<u32> = items.iter().flat_map(|i| world.where_is(*i)).collect();
                // What stands there is chosen, the thing at the right last.
                let mut there: Vec<ItemId> = items;
                there.retain(|i| places.of(*i).is_some());
                there.sort_by_key(|i| Some(*i) == now.thing);
                if !there.is_empty() {
                    self.choose(now, there);
                }
                for n in &all {
                    let layer = found::when(&world.places, *n, at).and_then(Layer::of);
                    if let Some(layer) = layer {
                        self.layers.0[layer as usize] = true;
                    }
                }
                Reach::of(&world.places, &all, at)
            }
        };
        if reach.has_rooms() && world.stage.busy() {
            // Which rooms are a house's isn't known before all is read.
            return;
        }
        self.brings = None;
        let housed = |cell| world.stage.is_housed(cell);
        if let Some((place, low, high)) = reach.look(housed) {
            match place {
                Place::Outdoors => stood.leave(),
                Place::Dungeon(block) => stood.enter(block),
            }
            stood.eye.frame(low, high, wide);
        }
    }

    /// How the view is to look at the world.
    fn look(&self, now: &Now<'_>, stood: &Stood, scene: &Scene<'_>) -> lyceum_stage::Look {
        let paint = |c: egui::Color32, strength: u8| -> Paint { [c.r(), c.g(), c.b(), strength] };
        let [old, new, changed, gone, later] = self.layers.0;
        let plain = [0; 4];
        // The colors of the marks, the lighter of the two looks': the ground is dark in both.
        let whens = When::ALL.map(|w| {
            let (shown, tint) = match w {
                When::Before => (old, plain),
                When::New => (new, paint(DARK.new.ink, 130)),
                When::Changed => (changed, paint(DARK.changed.ink, 130)),
                When::Gone => (gone, paint(DARK.gone.ink, 150)),
                When::Replaced => (changed, plain),
                When::Later => (later, paint(DARK.later.ink, 130)),
                When::Past => (false, plain),
            };
            WhenLook { shown, tint }
        });
        let marker = |c: egui::Color32| KindLook {
            marker: [c.r(), c.g(), c.b()],
            ..KindLook::default()
        };
        lyceum_stage::Look {
            camera: stood.eye.camera(),
            place: stood.place,
            month: month(now.at),
            // What the game shows, and what it never does.
            kinds: vec![marker(DARK.text), marker(DARK.faint)],
            whens,
            cut: stood.cut(&scene.floors),
            density: scene.sheet.density,
            marked: paint(DARK.changed.ink, 70),
            alone: true,
            ..lyceum_stage::Look::default()
        }
    }
}

/// Where in the world `point` is.
fn place_of(point: Point) -> DVec3 {
    lyceum_stage::world(point.cell, Vec3::ZERO) + DVec3::from_array(point.at)
}

/// What there is to see before the world is: what is done for it, and how `far` that is.
fn wait(ui: &Ui, rect: Rect, far: &Far, broken: bool) {
    /// How wide and high the line is that fills up.
    const LINE: Vec2 = vec2(240.0, 3.0);
    let (done, all) = (far.done(), far.all());
    let words = if broken {
        "The map can't be drawn because of a graphics card error.".to_owned()
    } else if done < all {
        let (done, all) = (number(done), count(all, "placement"));
        format!("Loading {done} of {all}")
    } else {
        "Drawing the map…".to_owned()
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, DARK.page);
    let (at, ink) = (rect.center(), DARK.weak);
    let said = painter.text(at, Align2::CENTER_CENTER, &words, theme::text(), ink);
    let r = ui.interact(said, ui.id().with("waits"), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
    if broken {
        return;
    }
    let line = Rect::from_center_size(at + vec2(0.0, 20.0), LINE);
    painter.rect_filled(line, CornerRadius::same(1), DARK.edge);
    // LINT-OK: how much of a line is filled.
    #[allow(clippy::cast_precision_loss)]
    let part = done as f32 / all.max(1) as f32;
    let there = line.with_max_x(line.min.x + LINE.x * part);
    painter.rect_filled(there, CornerRadius::same(1), DARK.accent);
}
