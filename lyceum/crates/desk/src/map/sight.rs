//! What every map of the window shares: the world on the graphics card, where everything in it
//! stands, and the land it stands on. It is made beside the window when a map is first shown, and
//! follows every change from then on, shown or not.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

use egui::{TextureId, TextureOptions};
use lyceum_annals::stands::Point;
use lyceum_annals::{Atlas, ItemId, Read};
use lyceum_stage::{Look, Stage, Thing, What};
use lyceum_window::{Frame, Gpu};

use super::eye::Stood;
use super::far::Far;
use super::ground::{self, Ground};
use super::names::Names;
use super::places::{class_of, Places};
use crate::doer::Picture;
use crate::files::{Files, Said};
use crate::job::{Jobs, Slot};
use crate::panel::Now;
use crate::starts::{self, Starts};

/// How many changes are remembered for a map that hasn't heard of them.
const HEARD: usize = 32;

/// The view the maps share.
#[derive(Default)]
pub(crate) struct Sight {
    /// Whether a map was ever shown: until then nothing is made.
    asked: bool,
    /// Which device the world is on: one that is lost is followed by another.
    device: u32,
    world: Slot<u32, World>,
    /// How much of the world was read for it.
    far: Arc<Far>,
    texture: Option<TextureId>,
    size: [u32; 2],
    pub(super) ground: Ground,
    names: Names,
    starts: starts::Held,
    shown: bool,
    /// The land isn't what it is to be yet; and whether it ever was, since the world is on the
    /// device.
    behind: bool,
    whole: bool,
    wants: Option<Wants>,
    drew: bool,
    /// What was let go of stays where it is until it is known what became of it.
    given: bool,
    go: Option<Go>,
    put: Option<ItemId>,
    /// From where the last map was looked at: another begins there.
    pub last: Option<Stood>,
}

/// Where the next map is to lead.
#[derive(Debug)]
pub(crate) enum Go {
    /// Where these stand.
    Things(Vec<ItemId>),
    /// Over these landblocks.
    Land(Vec<u16>),
    /// Into the rooms of this landblock, or over it when they are a house's.
    Rooms(u16),
    /// To this point, marked with what it is called.
    Spot(Point, String),
    /// Where the characters of the month start.
    Starts,
}

/// What a map is given to show.
pub(super) struct Shown<'a> {
    pub world: &'a mut World,
    /// The land of the month that is worked in, or of the month before.
    pub ground: &'a mut Ground,
    /// What there is to say of that land, when it isn't the month's own.
    pub says: Option<Said>,
    /// What its places are called.
    pub names: Option<&'a Atlas>,
    /// Where its characters start, for a map that shows it, once that was looked up.
    pub starts: Option<Option<&'a Starts>>,
    pub texture: TextureId,
}

/// What the map of a frame wants to see.
struct Wants {
    look: Look,
    size: [u32; 2],
    /// What is chosen in it.
    chosen: Vec<ItemId>,
    /// Whether the pointer is on it, and is told what it is on.
    points: bool,
}

/// The world as the maps have it.
pub(super) struct World {
    pub stage: Stage,
    pub places: Places,
    pub picture: Arc<Picture>,
    /// What the last changes did, for the maps to follow.
    pub heard: VecDeque<Heard>,
    /// What is outlined: the things chosen in the map, and the one the window shows.
    outlined: (Vec<ItemId>, Option<ItemId>),
    chosen: HashSet<u32>,
    /// What the hand holds, by the view's numbers.
    held: Vec<(u64, Option<u32>)>,
    /// What stands out, each by its bit.
    out: Option<Arc<Vec<u64>>>,
    /// What of the data files' own is outlined.
    fixed: Option<What>,
}

/// What a change did to where things stand.
pub(super) struct Heard {
    /// The picture before it and the one after it, by their numbers.
    pub from: u64,
    pub to: u64,
    /// Where everything stood before.
    pub was: Places,
    pub touched: Vec<ItemId>,
    /// What stands otherwise since.
    pub moved: Vec<u32>,
}

impl std::fmt::Debug for Sight {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sight")
            .field("made", &self.world.get().is_some())
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

impl Sight {
    pub fn new(last: Option<Stood>) -> Self {
        Self {
            last,
            ..Self::default()
        }
    }

    /// A frame begins: until a map says so, none is shown. What was made of the world since the
    /// last is taken in.
    pub fn begin(&mut self, frame: &mut Frame<'_>, jobs: &Jobs, picture: &Arc<Picture>) {
        self.shown = false;
        if !self.asked || self.world.has(&self.device) {
            return;
        }
        let (gpu, now) = (frame.gpu.clone(), Arc::clone(picture));
        let (waker, far) = (jobs.waker().clone(), Arc::clone(&self.far));
        let new = self.world.want(jobs, &self.device, move || {
            World::new(&gpu, now, &far, move || waker.wake())
        });
        let Some(world) = self.world.get_mut().filter(|_| new) else {
            return;
        };
        self.ground.renew();
        let view = world.stage.picture();
        self.texture = Some(frame.painter.show(view, TextureOptions::NEAREST));
        if world.picture.revision != picture.revision {
            // Changes were made while it was read.
            let mut touched = world.picture.view().draft.items();
            touched.extend(picture.view().draft.items());
            touched.sort_unstable();
            touched.dedup();
            world.follow(picture, &touched);
        }
    }

    /// The world is about to be read again: this picture of it isn't shown any more.
    pub fn put_away(&mut self, frame: &mut Frame<'_>) {
        if let Some(id) = self.texture.take() {
            frame.painter.forget(id);
        }
    }

    /// The device was lost, and there is another: the world is put there anew.
    pub fn renew(&mut self) {
        self.device += 1;
        (self.world, self.texture) = (Slot::default(), None);
        self.far = Arc::new(Far::of(self.far.all()));
        self.whole = false;
    }

    /// The world, once it is there, on the land of the month that is worked in, for a map that is
    /// shown, or of the month `before`; and where characters start, for one that shows that.
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        now: &Now<'_>,
        (before, starts): (bool, bool),
    ) -> Option<Shown<'_>> {
        self.shown = true;
        if !std::mem::replace(&mut self.asked, true) {
            self.far = Arc::new(Far::of(Places::count(now.picture)));
            ctx.request_repaint();
        }
        let world = self.world.get_mut()?;
        self.ground.follow(now, before, &mut world.stage);
        let there = now.files.there();
        let is_behind = there.is_none() || self.ground.is_behind(now.files);
        self.behind = now.files.are_given() && is_behind;
        let says = if self.whole {
            self.ground.says(now)
        } else {
            Some(Said {
                words: "Loading terrain…".to_owned(),
                act: None,
            })
        };
        Some(Shown {
            world,
            ground: &mut self.ground,
            says,
            names: self.names.get(now),
            starts: starts.then(|| self.starts.get(now)).flatten(),
            texture: self.texture?,
        })
    }

    /// The places of the month that is worked in that have names, once they are known.
    pub fn atlas(&mut self, now: &Now<'_>) -> Option<&Atlas> {
        self.names.get(now)
    }

    /// Where the characters of the month that is worked in start, once that was looked up;
    /// nothing in it where nobody at hand can say.
    pub fn starts(&mut self, now: &Now<'_>) -> Option<Option<&Starts>> {
        self.starts.get(now)
    }

    /// Whether the places of the month at `at` are known by their names.
    pub fn has_names(&self, at: usize) -> bool {
        self.names.has(at)
    }

    /// Whether there will never be a world to show.
    pub(super) fn is_broken(&self) -> bool {
        self.world.is_broken(&self.device)
    }

    /// How much of the world was read for the first picture of it.
    pub(super) fn far(&self) -> Arc<Far> {
        Arc::clone(&self.far)
    }

    /// Asks for the picture of `look`, `size` points large, with the things `chosen` outlined; and
    /// for another frame when what the pointer `points` at may be something else in it.
    pub(super) fn want(&mut self, look: Look, size: [u32; 2], chosen: Vec<ItemId>, points: bool) {
        self.wants = Some(Wants {
            look,
            size,
            chosen,
            points,
        });
    }

    /// Draws what the frame's map asked for, with `thing` outlined as well, and says whether
    /// another frame has to follow at once.
    pub fn draw(&mut self, frame: &mut Frame<'_>, thing: Option<ItemId>) -> bool {
        let wants = self.wants.take();
        let (Some(wants), Some(world)) = (wants, self.world.get_mut()) else {
            return false;
        };
        world.outline(wants.chosen, thing);
        let reads = world.stage.busy();
        let drew = world.stage.draw(&wants.look, wants.size);
        let whole = self.whole || !(self.behind || world.stage.busy());
        let is_news = std::mem::replace(&mut self.whole, whole) != whole;
        self.drew |= drew;
        if drew && self.size != wants.size {
            self.size = wants.size;
            if let Some(id) = self.texture {
                let view = world.stage.picture();
                frame.painter.show_as(id, view, TextureOptions::NEAREST);
            }
        }
        // What waited for all to be read goes on then.
        let news = world.stage.has_news() || (reads && !world.stage.busy());
        news || is_news || (drew && wants.points)
    }

    /// Whether anything was drawn since it was last asked.
    pub fn drew(&mut self) -> bool {
        std::mem::take(&mut self.drew)
    }

    /// The changes are others now.
    pub fn follow(&mut self, picture: &Arc<Picture>, touched: &[ItemId]) {
        self.names.follow(picture, touched);
        if let Some(world) = self.world.get_mut() {
            world.follow(picture, touched);
        }
    }

    /// An order was answered, and what was done with it is known.
    pub fn answered(&mut self) {
        self.given = false;
        if let Some(world) = self.world.get_mut() {
            world.hold(&[]);
        }
    }

    /// What is held was given to be done.
    pub(super) fn give(&mut self) {
        self.given = true;
    }

    /// Whether what was given isn't answered yet.
    pub(super) fn is_given(&self) -> bool {
        self.given
    }

    /// Whether the map that is shown isn't whole yet.
    pub fn is_busy(&self, files: &Files) -> bool {
        let land = self.ground.is_behind(files);
        let reads = self.world.get().is_none_or(|w| w.stage.busy()) && !self.is_broken();
        self.shown && (reads || land)
    }

    /// Has the next map lead there.
    pub fn go_to(&mut self, to: Go) {
        self.go = Some(to);
    }

    /// Has the next map put down one of the class `item` where the person says.
    pub fn put(&mut self, item: ItemId) {
        self.put = Some(item);
    }

    /// What the map was asked to show, and to put down.
    pub(super) fn asked_for(&mut self) -> (Option<Go>, Option<ItemId>) {
        (self.go.take(), self.put.take())
    }
}

impl World {
    /// Reads where everything in `picture` stands and puts it on the card, all of it, so that the
    /// window's first picture is as quick as any other. `wake` is called whenever it got on by a
    /// step of `far`, and from then on whenever more was read of the data files.
    fn new(
        gpu: &Gpu,
        picture: Arc<Picture>,
        far: &Far,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let more = |n| {
            if far.go(n) {
                wake();
            }
        };
        let (mut stage, places) = rayon::join(
            || Stage::new(&gpu.device, &gpu.queue, ground::none()),
            || Places::read(&picture, more),
        );
        stage.on_news(wake);
        stage.fill(places.everything());
        stage.draw(&Look::default(), [16, 16]);
        Self {
            stage,
            places,
            picture,
            heard: VecDeque::new(),
            outlined: (Vec::new(), None),
            chosen: HashSet::new(),
            held: Vec::new(),
            out: None,
            fixed: None,
        }
    }

    fn follow(&mut self, picture: &Arc<Picture>, touched: &[ItemId]) {
        let was = self.places.clone();
        let moved = self.places.follow(picture, touched);
        for (n, had) in &moved {
            let has = self.places.things(*n).count();
            for gone in has..*had {
                self.stage.set(u64::from(*n) << 8 | gone as u64, None);
            }
            self.lay(*n);
        }
        if self.heard.len() == HEARD {
            self.heard.pop_front();
        }
        self.heard.push_back(Heard {
            from: self.picture.revision,
            to: picture.revision,
            was,
            touched: touched.to_vec(),
            moved: moved.into_iter().map(|m| m.0).collect(),
        });
        self.picture = Arc::clone(picture);
        // A thing that was chosen before it stood anywhere is outlined where it stands now.
        let (chosen, thing) = std::mem::take(&mut self.outlined);
        self.outline(chosen, thing);
    }

    /// Stands the thing `n` where the world has it, in all of its months.
    fn lay(&mut self, n: u32) {
        let selected = self.chosen.contains(&n);
        for (number, thing) in self.places.things(n) {
            self.stage.set(number, Some(Thing { selected, ..thing }));
        }
    }

    /// Outlines the things `chosen`, and `thing`: where it stands, or whatever stands as one of
    /// it.
    fn outline(&mut self, chosen: Vec<ItemId>, thing: Option<ItemId>) {
        let now = (chosen, thing);
        if now == self.outlined {
            return;
        }
        let mut numbers: HashSet<u32> = now.0.iter().filter_map(|i| self.places.of(*i)).collect();
        if let Some(item) = thing {
            numbers.extend(self.where_is(item));
        }
        self.outlined = now;
        let was = std::mem::replace(&mut self.chosen, numbers);
        let others: Vec<u32> = was.symmetric_difference(&self.chosen).copied().collect();
        for n in others {
            self.lay(n);
        }
    }

    /// Outlines `what` of the data files' own, or nothing of it.
    pub fn point_out(&mut self, what: Option<What>) {
        if what != self.fixed {
            for (what, on) in [(self.fixed, false), (what, true)] {
                if let Some(what) = what {
                    self.stage.mark(what, on, false);
                }
            }
            self.fixed = what;
        }
    }

    /// The thing `item`, when it stands somewhere, or whatever stands as one of it.
    pub fn where_is(&self, item: ItemId) -> Vec<u32> {
        if let Some(n) = self.places.of(item) {
            return vec![n];
        }
        let view = self.picture.view();
        let is_class = view.annals.schema.classes() == Some(view.kind_of(item));
        let class = is_class.then(|| class_of(&view, item)).flatten();
        class.map_or_else(Vec::new, |class| self.places.one_of(class).collect())
    }

    /// Has these stand out, each by its bit, and what isn't among them be faint.
    pub fn stand_out(&mut self, out: Option<&Arc<Vec<u64>>>) {
        let same = match (&self.out, out) {
            (Some(was), Some(now)) => Arc::ptr_eq(was, now),
            (was, now) => was.is_none() && now.is_none(),
        };
        if same {
            return;
        }
        self.out = out.cloned();
        let has = out
            .cloned()
            .map(|words| -> Box<dyn Fn(u64) -> bool + Send> {
                Box::new(move |number| {
                    let n = number >> 8;
                    let word = usize::try_from(n / 64).ok().and_then(|w| words.get(w));
                    word.is_some_and(|w| w >> (n % 64) & 1 != 0)
                })
            });
        self.stage.stand_out(has);
    }

    /// Holds these things in the place of what was held: each with the number of what it is, when
    /// the world has it, which stands where it is held meanwhile.
    pub fn hold(&mut self, all: &[(Option<u32>, u64, Thing)]) {
        let was = std::mem::take(&mut self.held);
        for (number, n) in was {
            if all.iter().any(|a| a.1 == number) {
                continue;
            }
            match n {
                Some(n) => self.lay(n),
                None => self.stage.set(number, None),
            }
        }
        for (n, number, thing) in all {
            let held = Thing {
                held: true,
                selected: true,
                ..*thing
            };
            self.stage.set(*number, Some(held));
            self.held.push((*number, *n));
        }
    }
}
