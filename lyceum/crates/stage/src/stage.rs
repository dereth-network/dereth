//! The view itself.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use dereth_primitives::{DataId, Vec3};
use glam::DVec2;

use crate::book::Book;
use crate::card::{Blocks, Card};
use crate::files::Files;
use crate::frame::{Frame, Things};
use crate::kept::{Kept, Shape, NONE};
use crate::land::{Land, BLOCK};
use crate::lens::Lens;
use crate::look::{Camera, Look, Place, Side};
use crate::reader::{Reader, Want};
use crate::source::{Found, Layer, Read, Source};
use crate::thing::{flag, Record, Stand, Thing, What};

mod change;
mod dungeon;
mod point;

use change::Behind;
use dungeon::Dungeon;

/// How much of what was read one picture takes in, so that none waits long for it: so many
/// corners and faces, or so many things, each of which costs as much as `THING` of them.
const PORTION: usize = 150_000;
const THING: usize = 25;
/// How many models one reading job reads.
const TOGETHER: usize = 16;

/// Room for what stands on a world's land and in its houses, some 235,000 things, so that no
/// picture waits while the book grows.
const HOUSES: usize = 1 << 18;

/// How far from the eye plants grow, in landblocks, and how much farther they are kept.
const GROWN: i32 = 12;
const KEPT: i32 = 3;
/// The most landblocks a flat picture shows with their plants.
const PLANTED: usize = 1_200;

/// What a view has done so far, for whoever watches what it costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Pictures drawn.
    pub pictures: u64,
    /// Writes to the card's row of things, and how many things they wrote.
    pub writes: u64,
    pub things: u64,
    /// Everything that went to the card, in bytes.
    pub bytes: u64,
}

/// A view of a world: the land and what the data files stand on it, and every thing its host
/// names, kept on the graphics card and drawn into a picture the host shows.
///
/// Nothing here waits for a disk, and an edit costs what it touches: [`Self::set`] changes one
/// record of 48 bytes, and the next [`Self::draw`] shows it. A draw with nothing to show anew
/// does nothing.
pub struct Stage {
    card: Card,
    book: Book,
    kept: Kept,
    land: Arc<Land>,
    /// The rooms that belong to buildings, by landblock.
    housed: BTreeMap<u16, BTreeSet<u16>>,
    housed_changed: bool,
    /// The card's row of bits as it has it: which things are faint, and from `housed_at` on which
    /// rooms belong to buildings.
    bits: Vec<u32>,
    housed_at: usize,
    /// What of the data files stands, by the landblock and layer it was read with.
    own: HashMap<(u16, Layer), Vec<What>>,
    /// The flags a host gave the data files' own things.
    marks: HashMap<What, u32>,
    /// The landblocks whose land it marked.
    marked: Box<Blocks>,
    source: Arc<Source>,
    /// What of those files is being read, while anything is.
    behind: Behind,
    reader: Reader<Read>,
    /// What was read and isn't taken in yet.
    read: VecDeque<Read>,
    /// Models to be read, by their places.
    unread: Vec<(u32, Shape)>,
    /// The dungeon that was last looked at.
    dungeon: Option<Dungeon>,
    /// The landblocks whose plants stand or are being read.
    grown: HashSet<u16>,
    /// What the last picture was asked to show.
    last: Option<(Look, [u32; 2])>,
    changed: bool,
    work: Work,
}

impl std::fmt::Debug for Stage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stage")
            .field("slots", &self.book.records().len())
            .field("work", &self.work)
            .finish_non_exhaustive()
    }
}

impl Stage {
    /// A view of the world of `files`, drawn on the host's device, which needs nothing beyond
    /// wgpu's default limits. It begins to read at once. This call takes as long as the system
    /// takes to compile the shaders, which may be some tenths of a second.
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, files: Arc<dyn Files>) -> Self {
        let card = Card::new(device.clone(), queue.clone());
        let mut out = Self {
            kept: Kept::new(card.most()),
            card,
            book: Book::default(),
            land: Arc::default(),
            housed: BTreeMap::new(),
            housed_changed: true,
            bits: Vec::new(),
            housed_at: 0,
            own: HashMap::new(),
            marks: HashMap::new(),
            marked: Box::new([0; 2048]),
            source: Arc::new(Source::new(files)),
            behind: Behind::All,
            reader: Reader::new(),
            read: VecDeque::new(),
            unread: Vec::new(),
            dungeon: None,
            grown: HashSet::new(),
            last: None,
            changed: true,
            work: Work::default(),
        };
        out.book.reserve(HOUSES);
        out.ask_for_all();
        out
    }

    /// Ask for the land, and with it for everything: what stands on it is asked for once it is
    /// there, so that there is something to see as soon as can be.
    fn ask_for_all(&mut self) {
        let (was, line) = (Arc::clone(&self.land), self.card.line());
        self.ask(Want::Now, move |s| s.land(&was, &line));
    }

    fn ask(&mut self, want: Want, job: impl FnOnce(&Source) -> Read + Send + 'static) {
        let source = Arc::clone(&self.source);
        self.reader.ask(want, move || job(&source));
    }

    /// Stand the host's thing `number` as `thing` says, or take it away.
    pub fn set(&mut self, number: u64, thing: Option<Thing>) {
        let record = thing.map(|t| {
            let model = t.model.map_or(NONE, |id| self.model(Shape::Model(id)));
            Record::of(&t, model)
        });
        self.book.set(What::Thing(number), record);
    }

    /// Stand many things at once, each as [`Self::set`] does.
    pub fn fill(&mut self, things: impl IntoIterator<Item = (u64, Thing)>) {
        let things = things.into_iter();
        self.book.reserve(things.size_hint().0);
        for (number, thing) in things {
            self.set(number, Some(thing));
        }
    }

    /// Take every thing of the host's away.
    pub fn clear(&mut self) {
        for number in self.book.numbers() {
            self.book.set(What::Thing(number), None);
        }
    }

    /// Let only those of the host's things stand out that `out` says do, by their numbers, and
    /// draw the others faint: it is asked of every thing now, and of each that comes to stand
    /// later. A landblock's count is then of those that stand out. With none, all are alike.
    ///
    /// An answer that changes is given anew; a million things take it in in a moment.
    pub fn stand_out(&mut self, out: Option<Box<dyn Fn(u64) -> bool + Send>>) {
        self.changed |= out.is_some() != self.book.has_faint();
        self.book.stand_out(out);
    }

    /// Outline something of the data files' own, or leave it out of the picture, from now on
    /// and in every month it stands in. A host's thing says so itself.
    pub fn mark(&mut self, what: What, selected: bool, hidden: bool) {
        let bit = |on: bool, bit: u32| if on { bit } else { 0 };
        let flags = bit(selected, flag::SELECTED) | bit(hidden, flag::HIDDEN);
        if matches!(what, What::Thing(_)) {
            return;
        }
        if flags == 0 {
            self.marks.remove(&what);
        } else {
            self.marks.insert(what, flags);
        }
        if let Some(record) = self.book.record(what).copied() {
            self.book.set(what, Some(record.marked(flags)));
        }
    }

    /// Mark the land of these landblocks, and of no others: [`Look::marked`] is laid over it.
    pub fn mark_land(&mut self, blocks: impl IntoIterator<Item = u16>) {
        let mut marked: Box<Blocks> = Box::new([0; 2048]);
        for block in blocks {
            marked[usize::from(block / 32)] |= 1 << (block % 32);
        }
        if marked != self.marked {
            self.card.write_marked(&marked);
            self.marked = marked;
            self.changed = true;
        }
    }

    /// The place of the model `shape`, which is asked for when it is new.
    fn model(&mut self, shape: Shape) -> u32 {
        let (at, new) = self.kept.place(&shape);
        if new {
            self.unread.push((at, shape));
        }
        at
    }

    /// Whether anything is still being read. A host that isn't drawing anyway draws again soon
    /// while it is, to show what came.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.reader.busy() || !self.read.is_empty() || !self.unread.is_empty()
    }

    /// Have `call` called whenever something more was read, on the thread that read it, for a host
    /// that sleeps until something happens: it draws again then. The first that is given stays.
    pub fn on_news(&self, call: impl Fn() + Send + Sync + 'static) {
        self.reader.call(call);
    }

    /// Whether some of what was read waits for the next picture, because the last had enough to
    /// take in: a host draws again at once.
    #[must_use]
    pub fn has_news(&self) -> bool {
        !self.read.is_empty() || !self.unread.is_empty()
    }

    /// Wait until something more is read, for a program that wants a whole picture and has
    /// nothing else to do: draw, and while this says true, draw again.
    pub fn wait(&mut self) -> bool {
        self.ask_for_models();
        if self.read.is_empty() {
            self.read.extend(self.reader.wait());
        }
        !self.read.is_empty()
    }

    /// What it has done so far.
    #[must_use]
    pub fn work(&self) -> Work {
        Work {
            bytes: self.card.sent(),
            ..self.work
        }
    }

    /// The picture last drawn, colors as they are stored. A picture of another size is another
    /// view.
    #[must_use]
    pub const fn picture(&self) -> &wgpu::TextureView {
        self.card.picture()
    }

    /// The picture last drawn, to copy from.
    #[must_use]
    pub const fn texture(&self) -> &wgpu::Texture {
        self.card.texture()
    }

    /// Draw the world as `look` has it into a picture of `size` points, and say whether that
    /// was done: when nothing changed since the last picture it is still the right one.
    pub fn draw(&mut self, look: &Look, size: [u32; 2]) -> bool {
        let size = size.map(|s| s.clamp(1, self.card.longest()));
        self.take_in();
        let lens = Lens::new(&look.camera, size);
        let moved = !matches!(&self.last, Some((l, s)) if l == look && *s == size);
        if moved {
            self.look_ahead(look, &lens);
        }
        self.ask_for_models();
        if !moved && !self.changed && !self.book.is_changed() && !self.kept.is_changed() {
            return false;
        }
        self.tell();
        let slots = self.book.records().len().min(self.card.slots());
        let things = Things {
            slots,
            chosen: self.book.selected() > 0,
            faint: self.book.has_faint(),
            marked: self.marked.iter().any(|bits| *bits != 0),
            housed: self.housed_at,
        };
        let frame = Frame::new(look, &lens, &self.land, &things);
        self.card.draw(&frame, size, slots);
        self.last = Some((look.clone(), size));
        self.changed = false;
        self.work.pictures += 1;
        true
    }

    /// Send the card what changed.
    fn tell(&mut self) {
        let runs = self.book.changes();
        self.work.writes += runs.len() as u64;
        self.work.things += runs.iter().map(|r| r.len() as u64).sum::<u64>();
        self.card.write_things(self.book.records(), &runs);
        if let Some(news) = self.kept.news() {
            self.card.write_models(&news);
        }
        self.tell_bits();
    }

    /// Send the card which things are faint and which rooms belong to buildings: all of it when
    /// the rooms are others or the faint need more room, and else the words that changed.
    fn tell_bits(&mut self) {
        let room = self.card.slots().div_ceil(32);
        let (faint, run) = self.book.faded();
        if std::mem::take(&mut self.housed_changed) || room != self.housed_at {
            self.housed_at = room;
            self.bits.clear();
            self.bits.extend(faint.iter().take(room));
            self.bits.resize(room, 0);
            self.bits.append(&mut runs_of(&self.housed));
            self.card.write_bits(&self.bits, 0..self.bits.len());
        } else if let Some(run) = run.map(|r| r.start.min(room)..r.end.min(room)) {
            self.bits[run.clone()].copy_from_slice(&faint[run.clone()]);
            self.card.write_bits(&self.bits, run);
        }
    }

    /// Ask for the models things came to need.
    fn ask_for_models(&mut self) {
        let unread = std::mem::take(&mut self.unread);
        for some in unread.chunks(TOGETHER) {
            let some = some.to_vec();
            self.ask(Want::Next, move |s| s.models(some));
        }
    }

    /// Take in a portion of what was read.
    fn take_in(&mut self) {
        self.read.extend(std::iter::from_fn(|| self.reader.next()));
        let mut left = PORTION;
        while let Some(read) = self.read.pop_front() {
            let cost = match read {
                Read::Land(new) => {
                    if let Some((land, ground)) = new {
                        self.land = land;
                        self.card.stand_on(ground);
                        self.changed = true;
                    }
                    if matches!(self.behind, Behind::All) {
                        self.ask(Want::Now, Source::standing);
                    }
                    0
                }
                Read::Standing(blocks) => {
                    self.take_standing(blocks);
                    0
                }
                Read::Layer(block, layer, found, housed) => {
                    let old = self.own.get(&(block, layer)).map_or(0, Vec::len);
                    let cost = THING * (found.len() + old) + 1;
                    let rooms = found.iter().filter(|f| f.is_room()).count() + housed.len();
                    if layer == Layer::Housed {
                        self.housed_changed |= if housed.is_empty() {
                            self.housed.remove(&block).is_some()
                        } else {
                            self.housed.insert(block, housed.clone()) != Some(housed)
                        };
                        self.changed |= self.housed_changed;
                    } else if layer == Layer::Dungeon && self.looks_into(block) {
                        self.dungeon = Some(Dungeon::new(block, Some(rooms)));
                    }
                    self.stand_all(block, layer, found);
                    cost
                }
                Read::Models(models) => {
                    let mut cost = 1;
                    for (at, mesh, from) in models {
                        cost += mesh.as_ref().map_or(0, |m| m.corners.len() + m.faces.len());
                        self.kept.put(at, mesh.as_ref());
                        self.kept.made_from(at, from);
                    }
                    cost
                }
            };
            left = left.saturating_sub(cost);
            if left == 0 {
                return;
            }
        }
    }

    /// Take in what stands outdoors: a landblock at a time from here on, and then the rooms of
    /// the buildings among it.
    fn take_standing(&mut self, blocks: Vec<(u16, Vec<Found>)>) {
        let there: HashSet<u16> = blocks.iter().map(|(b, _)| *b).collect();
        let mut housed = HashSet::new();
        for (block, found) in blocks {
            if found
                .iter()
                .any(|f| matches!(f.what, What::Building { .. }))
            {
                housed.insert(block);
                self.ask(Want::Later, move |s| s.rooms(block, Layer::Housed));
            }
            self.read
                .push_back(Read::Layer(block, Layer::Standing, found, BTreeSet::new()));
        }
        // What stood in the files before and has nothing in these.
        let gone: Vec<(u16, Layer)> = self
            .own
            .keys()
            .filter(|(b, layer)| match layer {
                Layer::Standing => !there.contains(b),
                Layer::Housed => !housed.contains(b),
                Layer::Dungeon | Layer::Growth => false,
            })
            .copied()
            .collect();
        for (block, layer) in gone {
            self.read
                .push_back(Read::Layer(block, layer, Vec::new(), BTreeSet::new()));
        }
    }

    /// Whether the rooms of `block` are the last that were looked at.
    fn looks_into(&self, block: u16) -> bool {
        self.dungeon.as_ref().is_some_and(|d| d.block() == block)
    }

    /// Stand what was found in `layer` of `block` in place of what stood there.
    fn stand_all(&mut self, block: u16, layer: Layer, mut found: Vec<Found>) {
        if layer == Layer::Growth && !self.grown.contains(&block)
            || layer == Layer::Dungeon && !self.looks_into(block)
        {
            // The camera went elsewhere meanwhile.
            found.clear();
        }
        let new: Vec<What> = found.iter().map(|f| f.what).collect();
        for f in found {
            let model = self.model(f.shape);
            let marks = self.marks.get(&f.what).copied().unwrap_or(0);
            let record = Record::own(f.kind, f.cell, &f.frame, f.size, model).marked(marks);
            self.book.set(f.what, Some(record));
        }
        let old = if new.is_empty() {
            self.own.remove(&(block, layer))
        } else {
            self.own.insert((block, layer), new)
        };
        let now: HashSet<What> = match (&old, self.own.get(&(block, layer))) {
            (Some(old), Some(new)) if old != new => new.iter().copied().collect(),
            (Some(_), Some(_)) | (None, _) => return,
            (Some(_), None) => HashSet::new(),
        };
        for what in old.into_iter().flatten().filter(|w| !now.contains(w)) {
            self.book.set(what, None);
        }
    }

    /// Ask for what a new look needs that isn't kept for the whole world: a dungeon's rooms,
    /// and the plants near the camera.
    fn look_ahead(&mut self, look: &Look, lens: &Lens) {
        if let Place::Dungeon(block) = look.place {
            if !self.looks_into(block) {
                if let Some(old) = self.dungeon.replace(Dungeon::new(block, None)) {
                    self.stand_all(old.block(), Layer::Dungeon, Vec::new());
                }
                self.ask(Want::Now, move |s| s.rooms(block, Layer::Dungeon));
            }
        }
        if look.place != Place::Outdoors || !look.own.growth {
            return;
        }
        let (wanted, keep) = planted(&look.camera, lens);
        let far: Vec<u16> = self.grown.iter().filter(|&&b| !keep(b)).copied().collect();
        for block in far {
            self.grown.remove(&block);
            // Let go by portions too: a camera that jumps leaves whole forests behind.
            self.read.push_back(Read::Layer(
                block,
                Layer::Growth,
                Vec::new(),
                BTreeSet::new(),
            ));
        }
        for block in wanted {
            if self.grown.insert(block) {
                self.ask(Want::Next, move |s| s.growth(block));
            }
        }
    }

    /// Where `what` stands and as what, once it is read; nothing for ground and counts, and for
    /// what isn't kept because the camera is elsewhere.
    #[must_use]
    pub fn stand(&self, what: What) -> Option<Stand> {
        let record = self.book.record(what)?;
        Some(Stand {
            cell: record.cell,
            frame: record.frame(),
            size: record.size,
            model: match self.kept.shape(record.model()) {
                Some(Shape::Model(id)) => Some(*id),
                _ => None,
            },
        })
    }

    /// How large the model `id` is: the middle of the box around it and how far its farthest
    /// corner is from there, in its own meters. Nothing until it is read.
    #[must_use]
    pub fn bounds(&mut self, id: DataId) -> Option<(Vec3, f32)> {
        let at = self.model(Shape::Model(id));
        let m = self.kept.model(at);
        let [x, y, z] = m.center;
        (m.count > 0).then(|| (Vec3::new(x, y, z), m.radius))
    }
}

/// The landblocks whose plants `lens` shows, and which to keep once they are read.
fn planted(camera: &Camera, lens: &Lens) -> (Vec<u16>, impl Fn(u16) -> bool) {
    // LINT-OK: landblocks, clamped to somewhat beyond the map.
    #[allow(clippy::cast_possible_truncation)]
    let block = |v: f64| (v / f64::from(BLOCK)).floor().clamp(-1e4, 1e4) as i32;
    let ring = f64::from(GROWN) * f64::from(BLOCK);
    let half = lens.size * 0.5 / lens.scale;
    let reach = match camera {
        Camera::Free { .. } => DVec2::splat(ring),
        Camera::Flat { side, .. } => {
            let right = lens.right.truncate().abs() * half.x;
            right
                + match side {
                    Side::Top => lens.up.truncate().abs() * half.y,
                    Side::Front | Side::Side => lens.ahead.truncate().abs() * ring / 3.0,
                }
        }
    };
    let (low, high) = (lens.eye.truncate() - reach, lens.eye.truncate() + reach);
    let (x, y) = ((block(low.x), block(high.x)), (block(low.y), block(high.y)));
    let eye = (block(lens.eye.x), block(lens.eye.y));
    let round = matches!(camera, Camera::Free { .. });
    let many = i64::from(x.1 - x.0 + 1) * i64::from(y.1 - y.0 + 1);
    let shows = round || many <= PLANTED as i64;
    let within = move |bx: i32, by: i32, more: i32| {
        let (dx, dy) = (bx - eye.0, by - eye.1);
        if round {
            dx * dx + dy * dy <= (GROWN + more) * (GROWN + more)
        } else {
            (x.0 - more..=x.1 + more).contains(&bx) && (y.0 - more..=y.1 + more).contains(&by)
        }
    };
    let mut wanted: Vec<(i32, u16)> = if shows {
        (x.0.max(0)..=x.1.min(254))
            .flat_map(|bx| (y.0.max(0)..=y.1.min(254)).map(move |by| (bx, by)))
            .filter(|&(bx, by)| within(bx, by, 0))
            .map(|(bx, by)| {
                let (dx, dy) = (bx - eye.0, by - eye.1);
                // LINT-OK: 0 to 254 each.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let b = (bx << 8 | by) as u16;
                (dx * dx + dy * dy, b)
            })
            .collect()
    } else {
        Vec::new()
    };
    wanted.sort_unstable();
    let keep = move |b: u16| shows && within(i32::from(b >> 8), i32::from(b & 0xFF), KEPT);
    (wanted.into_iter().map(|(_, b)| b).collect(), keep)
}

/// Which rooms belong to buildings, as the card reads it: for each landblock where its run
/// begins, zero for none; a run is how many rooms it covers, then a bit for each of them.
fn runs_of(housed: &BTreeMap<u16, BTreeSet<u16>>) -> Vec<u32> {
    let mut out = vec![0; 65_536];
    for (block, rooms) in housed {
        let last = rooms.last().map_or(0, |r| usize::from(r - 0x100) + 1);
        // LINT-OK: a few hundred thousand words.
        #[allow(clippy::cast_possible_truncation)]
        let at = out.len() as u32;
        out[usize::from(*block)] = at;
        let mut bits = vec![0u32; last.div_ceil(32)];
        for room in rooms {
            let i = usize::from(room - 0x100);
            bits[i / 32] |= 1 << (i % 32);
        }
        // LINT-OK: a landblock has fewer than 65,536 rooms.
        #[allow(clippy::cast_possible_truncation)]
        out.push(last as u32);
        out.append(&mut bits);
    }
    out
}
