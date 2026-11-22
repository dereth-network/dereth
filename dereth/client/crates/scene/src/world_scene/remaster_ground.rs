//! The ground the remaster draws, the scene's half: the world's landscape vertices its grid of
//! patches is drawn from, and, while it draws the visual offset over retail's surface (see
//! [`dereth_terrain::land::drawn`]), each near block's offset and where what stands on the ground
//! is drawn on it: bodies, items, particles, the targeting ring, the scenery and the camera.
//!
//! Collision, physics, line of sight, picking and the server never see the offset. Buildings,
//! static objects, roads and water pin it to nought, so they and their rooms stand where they
//! always did.
//!
//! What stands on the ground is drawn standing on it at every distance: near the eye on the near
//! offset, far off on the far ground, and in between on the two mixed as the ground mixes them.
//! A piece of scenery carries how far it is drawn above where it stands on each, and the
//! remaster mixes the two by its distance from the eye frame by frame.

use std::collections::HashMap;
use std::sync::{mpsc, Arc};

use dereth_assets::Decode as _;
use dereth_dat::{DbType, RetailDatStore};
use dereth_primitives::land_grid::LandGrid;
use dereth_primitives::{DataId, Frame, Vec3};
use dereth_remaster::scene as rm;
use dereth_terrain::land::drawn::{
    self, GroundSource, Knob, Knobs, Pin, Point, Vertex, BLOCK_METERS,
};

/// The default grid's world's landscape vertices a side.
#[cfg(test)]
pub(crate) const WORLD_SIDE: usize = 2041;
/// The height above a model's base its footprint is taken from: what meets the ground.
const FOOT: f32 = 2.5;
/// How far above a body's feet the camera that follows it pivots, meters: about its eyes.
const CAMERA_PIVOT: f32 = 1.6;
/// How far apart the camera's line from that pivot is tried against the drawn ground, meters.
const BOOM_STEP: f32 = 0.25;
/// The most blocks whose offset is worked out in one frame.
const FIELDS_A_FRAME: usize = 6;

/// Where the ground's shift for `object` is taken (render space): where it stands, or for an
/// object held by another, where the body holding it stands (through holders held in turn), so
/// what is held is drawn raised or sunk with the body holding it and stays in its hand, however
/// high the hand holds it.
pub(crate) fn stance(
    ws: &dereth_client_runtime::world_state::WorldState,
    object: &dereth_client_runtime::world_state::WorldObject,
) -> Vec3 {
    let mut o = object;
    // A holder chain no longer than the objects there are: a malformed cycle ends.
    for _ in 0..=ws.objects.len() {
        let Some((holder, _)) = o.sim.parent else {
            return o.frame.origin;
        };
        if ws.player_object == Some(holder) {
            if let Some(c) = ws.character.as_ref() {
                return drawn_feet(c);
            }
        }
        match ws.objects.get(&holder) {
            Some(h) => o = h,
            None => return o.frame.origin,
        }
    }
    object.frame.origin
}

/// Where the player's body is drawn this frame (render space): where physics has its feet, moved
/// along its way between its ticks. The ground the body is lifted onto, and the camera's rise with
/// it, are taken here, so both ride the drawn ground every frame: taken where physics has the
/// feet, they would hold still between ticks and step with each one.
pub(crate) fn drawn_feet(c: &dereth_client_runtime::character::Character) -> Vec3 {
    let o = c.render_frame().origin;
    let off = c.drawn_offset();
    Vec3::new(o.x + off.x, o.y + off.y, o.z + off.z)
}

/// The most bodies the fine relief is leveled under.
pub(crate) const LEVELED_BODIES: usize = 32;
/// How far from the eye a body's ground is leveled, meters: past it the fine relief is too small
/// to see under a body.
pub(crate) const LEVELED_WITHIN: f32 = 80.0;

/// The knobs a block's offset is made from: a change to any throws the offsets away.
const FIELD_KNOBS: [Knob; 18] = [
    Knob::Round,
    Knob::WalkCap,
    Knob::PinFade,
    Knob::PinBuildingMargin,
    Knob::PinStaticMargin,
    Knob::PinRoads,
    Knob::PinWater,
    Knob::PinWaterLevel,
    Knob::Cliffs,
    Knob::CliffCap,
    Knob::CliffCapTall,
    Knob::CliffTallRelief,
    Knob::CliffEdge,
    Knob::CliffGrowth,
    Knob::CliffBand,
    Knob::CliffRiser,
    Knob::CliffNoise,
    Knob::CliffNoiseScale,
];

/// The world's landscape vertices on its land grid, [`World::side`] a side, row by row from the
/// south.
#[derive(Debug)]
pub(crate) struct World {
    /// The grid the vertices lie on.
    pub(crate) grid: LandGrid,
    /// The vertices along a side.
    pub(crate) side: usize,
    pub(crate) heights: Arc<Vec<f32>>,
    pub(crate) words: Arc<Vec<u16>>,
    /// Where the water lies about each vertex and its level, as [`drawn::shore::held`] holds it.
    pub(crate) water: Arc<Vec<[u16; 2]>>,
    /// One bit a vertex, least significant first: set when the square it is the south-west
    /// corner of is cut from that corner to its north-east one.
    pub(crate) cuts: Arc<Vec<u8>>,
}

impl World {
    /// Vertices of a world on the default grid, its squares cut by the default grid's hash.
    #[cfg(test)]
    pub(crate) fn on_default_grid(
        heights: Vec<f32>,
        words: Vec<u16>,
        water: Vec<[u16; 2]>,
    ) -> Self {
        let side = drawn::world_vertices(&LandGrid::DEFAULT);
        Self {
            grid: LandGrid::DEFAULT,
            side,
            heights: Arc::new(heights),
            words: Arc::new(words),
            water: Arc::new(water),
            cuts: Arc::new(rm::DrawnWorld::cut_bits(side, |x, y| {
                dereth_terrain::land::mesh::sw_to_ne_cut(x, y)
            })),
        }
    }
}

impl GroundSource for World {
    fn vertex(&self, gx: i32, gy: i32) -> Option<Vertex> {
        let side = i32::try_from(self.side).ok()?;
        if !(0..side).contains(&gx) || !(0..side).contains(&gy) {
            return None;
        }
        let k = usize::try_from(gy).ok()? * self.side + usize::try_from(gx).ok()?;
        Some(Vertex {
            height: self.heights[k],
            word: self.words[k],
        })
    }

    fn spacing(&self) -> f32 {
        self.grid.vertex_spacing()
    }

    fn side(&self) -> i32 {
        i32::try_from(self.side).unwrap_or(0)
    }

    fn cut(&self, gx: i32, gy: i32) -> bool {
        let (Ok(x), Ok(y)) = (usize::try_from(gx), usize::try_from(gy)) else {
            return false;
        };
        let k = y * self.side + x;
        x < self.side
            && self
                .cuts
                .get(k / 8)
                .is_some_and(|b| (b >> (k % 8)) & 1 != 0)
    }
}

/// Every landblock of the cell file on the world's land `grid`, its heights through `table`:
/// deep sea where the file has none; where the water lies about them; and each square's cut, the
/// record's own where it stores them and the default grid's hash where it does not.
fn read_world(store: &RetailDatStore, table: &[f32; 256], grid: LandGrid) -> World {
    let side = drawn::world_vertices(&grid);
    let squares = grid.squares_per_side();
    let mut heights = vec![0.0f32; side * side];
    let mut words = vec![20u16 << 2; side * side];
    let mut cuts = rm::DrawnWorld::cut_bits(side, dereth_terrain::land::mesh::sw_to_ne_cut);
    for bx in 0..255usize {
        for by in 0..255usize {
            // LINT-OK: block coordinates, 0..255.
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            let Some(lb) = dereth_client_runtime::world_build::read_landblock_on(
                store, &grid, bx as i32, by as i32,
            ) else {
                continue;
            };
            let (h, t, fine) = (lb.grid_height(), lb.grid_terrain(), lb.grid_fine());
            for i in 0..=squares {
                for j in 0..=squares {
                    let v = i * (squares + 1) + j;
                    let k = (by * squares + j) * side + bx * squares + i;
                    // A finer grid's fine height; a 9 x 9 block's vertex is its table entry.
                    heights[k] = match fine {
                        Some(f) => dereth_primitives::land_grid::fine_height(table, h[v], f[v]),
                        None => table[usize::from(h[v])],
                    };
                    words[k] = t[v];
                    let cut = (i < squares && j < squares).then(|| lb.cut(i, j));
                    if let Some(Some(cut)) = cut {
                        let bit = 1u8 << (k % 8);
                        if cut {
                            cuts[k / 8] |= bit;
                        } else {
                            cuts[k / 8] &= !bit;
                        }
                    }
                }
            }
        }
    }
    let water = drawn::shore::held_field_spaced(side, grid.vertex_spacing(), &heights, &words);
    World {
        grid,
        side,
        heights: Arc::new(heights),
        words: Arc::new(words),
        water: Arc::new(water),
        cuts: Arc::new(cuts),
    }
}

/// A model's footprint in its own space: the box, east and north, of its vertices within
/// [`FOOT`] of its base; `None` for a model with none there.
fn footprint(store: &RetailDatStore, id: DataId) -> Option<[f32; 4]> {
    let mut boxed: Option<[f32; 4]> = None;
    model_points(store, id, |p| {
        if p.z > FOOT {
            return;
        }
        let b = boxed.get_or_insert([p.x, p.y, p.x, p.y]);
        b[0] = b[0].min(p.x);
        b[1] = b[1].min(p.y);
        b[2] = b[2].max(p.x);
        b[3] = b[3].max(p.y);
    })?;
    boxed
}

/// Each vertex of a model in its own space, its parts at rest, handed to `take`; `None` for a
/// model that does not read.
fn model_points(store: &RetailDatStore, id: DataId, mut take: impl FnMut(Vec3)) -> Option<()> {
    let gfxobj = |id: DataId| -> Option<dereth_assets::GfxObj> {
        let bytes = store.read_typed(DbType::GfxObj, id).ok()?;
        dereth_assets::GfxObj::decode_payload_in(store.era_of(id), id, &bytes).ok()
    };
    match id.0 >> 24 {
        0x01 => {
            for v in &gfxobj(id)?.vertex_array.vertices {
                take(v.position);
            }
        }
        0x02 => {
            let bytes = store.read_typed(DbType::Setup, id).ok()?;
            let setup =
                dereth_assets::Setup::decode_payload_in(store.era_of(id), id, &bytes).ok()?;
            let rest = setup
                .placement_frames
                .get(&0x65)
                .or_else(|| setup.placement_frames.get(&0))
                .map(|p| p.frames.clone())
                .unwrap_or_default();
            for (k, part) in setup.parts.iter().enumerate() {
                let at = rest.get(k).copied().unwrap_or_default();
                let Some(g) = gfxobj(*part) else {
                    continue;
                };
                for v in &g.vertex_array.vertices {
                    take(dereth_primitives::frame::localtoglobal(&at, v.position));
                }
            }
        }
        _ => return None,
    }
    Some(())
}

/// The footprint `fp` of an object placed at `frame` in block `(bx, by)`, with `margin` round it,
/// as global ground kept at retail's height.
fn pin_of(fp: [f32; 4], frame: &Frame, (bx, by): (i32, i32), margin: f32) -> Pin {
    let middle = Vec3::new((fp[0] + fp[2]) * 0.5, (fp[1] + fp[3]) * 0.5, 0.0);
    let at = dereth_primitives::frame::localtoglobal(frame, middle);
    let east = dereth_primitives::frame::localtoglobal(
        &Frame::new(Vec3::ZERO, frame.rotation),
        Vec3::new(1.0, 0.0, 0.0),
    );
    let len = (east.x * east.x + east.y * east.y).sqrt();
    let axis = if len > 1e-4 {
        (east.x / len, east.y / len)
    } else {
        (1.0, 0.0)
    };
    // LINT-OK: block coordinates, far inside f32's exact range.
    #[allow(clippy::cast_precision_loss)]
    let (ox, oy) = (bx as f32 * BLOCK_METERS, by as f32 * BLOCK_METERS);
    Pin {
        x: ox + at.x,
        y: oy + at.y,
        half: ((fp[2] - fp[0]) * 0.5, (fp[3] - fp[1]) * 0.5),
        axis,
        margin,
    }
}

/// What works blocks' offsets out: the pins standing near each block, read once, and each
/// model's footprint.
#[derive(Debug, Default)]
struct FieldMaker {
    pins: HashMap<(i32, i32), Arc<Vec<Pin>>>,
    footprints: HashMap<DataId, Option<[f32; 4]>>,
}

impl FieldMaker {
    /// The pins standing on block `block` or near enough to reach it, worked out once.
    fn pins_for(
        &mut self,
        store: Option<&RetailDatStore>,
        block: (i32, i32),
        knobs: &Knobs,
    ) -> Arc<Vec<Pin>> {
        if let Some(p) = self.pins.get(&block) {
            return Arc::clone(p);
        }
        let reach = knobs.get(Knob::PinFade) + 48.0;
        // LINT-OK: block coordinates, far inside f32's exact range.
        #[allow(clippy::cast_precision_loss)]
        let (lo, hi) = (
            (
                block.0 as f32 * BLOCK_METERS - reach,
                block.1 as f32 * BLOCK_METERS - reach,
            ),
            (
                (block.0 + 1) as f32 * BLOCK_METERS + reach,
                (block.1 + 1) as f32 * BLOCK_METERS + reach,
            ),
        );
        let mut pins = Vec::new();
        for nx in block.0 - 1..=block.0 + 1 {
            for ny in block.1 - 1..=block.1 + 1 {
                let Some(store) = store else {
                    continue;
                };
                let Some(info) = dereth_client_runtime::world_build::read_lbi(store, nx, ny) else {
                    continue;
                };
                let objects = info
                    .buildings
                    .iter()
                    .map(|b| (b.id, b.frame, knobs.get(Knob::PinBuildingMargin)))
                    .chain(
                        info.objects
                            .iter()
                            .map(|o| (o.id, o.frame, knobs.get(Knob::PinStaticMargin))),
                    )
                    .collect::<Vec<_>>();
                for (id, frame, margin) in objects {
                    let fp = *self
                        .footprints
                        .entry(id)
                        .or_insert_with(|| footprint(store, id));
                    let Some(fp) = fp else {
                        continue;
                    };
                    let pin = pin_of(fp, &frame, (nx, ny), margin);
                    let r = pin.reach();
                    if pin.x + r >= lo.0
                        && pin.x - r <= hi.0
                        && pin.y + r >= lo.1
                        && pin.y - r <= hi.1
                    {
                        pins.push(pin);
                    }
                }
            }
        }
        let pins = Arc::new(pins);
        self.pins.insert(block, Arc::clone(&pins));
        pins
    }

    /// Block `block`'s offset over `world` under `knobs`, its pins read from `store`.
    fn make(
        &mut self,
        store: Option<&RetailDatStore>,
        world: &World,
        block: (i32, i32),
        knobs: &Knobs,
    ) -> drawn::BlockField {
        let pins = self.pins_for(store, block, knobs);
        drawn::block_field(world, block, &pins, knobs)
    }
}

/// A block's offset asked of the thread, and the knobs it is worked out under, with their
/// generation: one worked out under knobs since thrown away is not held.
struct FieldJob {
    generation: u64,
    block: (i32, i32),
    world: Arc<World>,
    knobs: Knobs,
}

/// A block's offset the thread worked out.
struct FieldDone {
    generation: u64,
    block: (i32, i32),
    field: drawn::BlockField,
}

/// The thread blocks' offsets are worked out on, in the order they are asked for.
#[derive(Debug)]
struct FieldWorker {
    jobs: mpsc::Sender<FieldJob>,
    done: mpsc::Receiver<FieldDone>,
    /// The blocks asked for and not yet taken.
    asked: std::collections::HashSet<(i32, i32)>,
}

impl FieldWorker {
    /// The thread, its pins read from `store`; `None` where no thread starts.
    fn start(store: Option<Arc<RetailDatStore>>) -> Option<Self> {
        let (jobs, asked) = mpsc::channel::<FieldJob>();
        let (send, done) = mpsc::channel();
        crate::workers::spawn("drawn ground offsets", move || {
            let mut maker = FieldMaker::default();
            let mut generation = None;
            for job in asked {
                // The pins are read under the knobs, so new knobs read them again.
                if generation != Some(job.generation) {
                    maker.pins.clear();
                    generation = Some(job.generation);
                }
                let field = maker.make(store.as_deref(), &job.world, job.block, &job.knobs);
                let worked = FieldDone {
                    generation: job.generation,
                    block: job.block,
                    field,
                };
                if send.send(worked).is_err() {
                    return;
                }
            }
        })
        .ok()?;
        Some(Self {
            jobs,
            done,
            asked: std::collections::HashSet::new(),
        })
    }
}

/// One block's near offset.
#[derive(Debug, Clone)]
pub(crate) struct Tile {
    /// A number of its own, so the remaster sees a tile worked out again.
    pub(crate) generation: u64,
    /// The offset bodies stand on, [`drawn::SIDE`] a side.
    pub(crate) offset: Arc<Vec<f32>>,
    /// How much of it the pins leave.
    pub(crate) weight: Arc<Vec<f32>>,
    /// The part of it the rock bands make.
    pub(crate) bands: Arc<Vec<f32>>,
}

/// The remaster's ground in the scene.
#[derive(Debug, Default)]
pub(crate) struct RemasterGround {
    knobs: Knobs,
    world: Option<Arc<World>>,
    world_serial: u64,
    loading: Option<mpsc::Receiver<World>>,
    fields: HashMap<(i32, i32), Tile>,
    /// The number the next tile takes.
    next_tile: u64,
    /// What works the offsets out here, on the frame's thread.
    maker: FieldMaker,
    /// What works them out on a thread of its own, ahead of need, once one is started; `None`
    /// where there are no threads.
    worker: Option<FieldWorker>,
    /// Whether a worker was asked for.
    worker_tried: bool,
    /// Bumped whenever the offsets are thrown away for new knobs.
    field_generation: u64,
    /// Bumped whenever any knob changes.
    knobs_serial: u64,
    /// Whether the offset is drawn this frame.
    pub(crate) active: bool,
    /// Whether the ground is drawn this frame on a grid finer than a land cell, which lays no
    /// offset but does lay the water's bed.
    bed_only: bool,
    /// Where render space's origin lies in the world, meters east and north.
    pub(crate) global: (f32, f32),
    /// The viewer's block.
    pub(crate) viewer: (i32, i32),
    /// The eye, render space.
    pub(crate) eye: Vec3,
    /// Where the rock bands on unwalkable ground are drawn.
    pub(crate) cliff_shelves: drawn::CliffShelves,
    /// The world's land grid, as its region gives it.
    pub(crate) grid: LandGrid,
}

impl RemasterGround {
    /// The knobs the ground is drawn with.
    pub(crate) fn knobs(&self) -> &Knobs {
        &self.knobs
    }

    /// Draw the ground with `knobs` from now on.
    pub(crate) fn set_knobs(&mut self, knobs: Knobs) {
        let changed = knobs.changed_from(&self.knobs);
        self.knobs = knobs;
        if !changed.is_empty() {
            self.knobs_serial += 1;
        }
        if changed.iter().any(|k| FIELD_KNOBS.contains(k)) {
            self.fields.clear();
            self.maker.pins.clear();
            if let Some(w) = self.worker.as_mut() {
                w.asked.clear();
            }
            self.field_generation += 1;
        }
    }

    /// One frame's upkeep: the world's vertices, asked for from `store` when the grid wants them
    /// and they have not been, and waited for on the next frame `at_once` ([`Self::ask_for_world`]);
    /// whether the offset is drawn; and the far ground, drawn only out to the `horizon`.
    pub(crate) fn step(
        &mut self,
        (grid, offset, horizon): (bool, bool, bool),
        at_once: bool,
        store: &Arc<RetailDatStore>,
        table: &[f32; 256],
        land: LandGrid,
    ) {
        self.grid = land;
        if self.knobs.on(Knob::Far) != horizon {
            let mut k = self.knobs.clone();
            k.set(Knob::Far, if horizon { 1.0 } else { 0.0 });
            self.set_knobs(k);
        }
        if grid {
            let store = Arc::clone(store);
            let table = *table;
            self.ask_for_world(at_once, move || read_world(&store, &table, land));
        }
        let drawn = grid && offset && self.knobs.on(Knob::Ground);
        let finer = self
            .world
            .as_ref()
            .is_some_and(|w| !drawn::offset_drawn_on(&w.grid));
        self.active = drawn && !finer && self.world.is_some();
        self.bed_only = drawn && finer;
    }

    /// How far in from the water's edge its bed slopes down, where the ground is drawn on a grid
    /// finer than a land cell with the water drawn as water: there no offset is laid, but the bed
    /// still lies where physics stands a body in the water. `None` elsewhere.
    pub(crate) fn bed_without_offset(&self) -> Option<f32> {
        (self.bed_only && self.knobs.on(Knob::Water)).then(|| self.knobs.get(Knob::BedSlope))
    }

    /// The world's vertices, `read` on a thread of their own from the first frame that asks for
    /// them, and taken on the first frame after that they are ready. `at_once`, as an offline run
    /// or a capture builds the landscape, the frame after the one that asked waits for them: they
    /// are read beside that frame's own work, and every frame after it draws the far ground. Until
    /// they are taken the ground is drawn only across the blocks held, and a block not yet held
    /// is a hole in it.
    fn ask_for_world(&mut self, at_once: bool, read: impl FnOnce() -> World + Send + 'static) {
        if self.world.is_some() {
            return;
        }
        if self.loading.is_none() {
            let (send, receive) = mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("landscape vertices".to_owned())
                .spawn(move || {
                    let _ = send.send(read());
                });
            if spawned.is_ok() {
                self.loading = Some(receive);
            }
        } else if at_once {
            self.wait_for_world();
            return;
        }
        if let Some(world) = self.loading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.world = Some(Arc::new(world));
            self.world_serial += 1;
            self.loading = None;
        }
    }

    /// Wait for the world's vertices, where they are being read, and take them.
    pub(crate) fn wait_for_world(&mut self) {
        if let Some(world) = self.loading.take().and_then(|r| r.recv().ok()) {
            self.world = Some(Arc::new(world));
            self.world_serial += 1;
        }
    }

    /// The world's vertices and their serial, once read.
    pub(crate) fn world(&self) -> Option<(&Arc<World>, u64)> {
        self.world.as_ref().map(|w| (w, self.world_serial))
    }

    /// Block `block`'s offset, worked out now if it has not been; `None` before the world's
    /// vertices are read.
    fn field(&mut self, store: Option<&RetailDatStore>, block: (i32, i32)) -> Option<Tile> {
        if let Some(t) = self.fields.get(&block) {
            return Some(t.clone());
        }
        let world = Arc::clone(self.world.as_ref()?);
        let field = self.maker.make(store, &world, block, &self.knobs);
        Some(self.hold_field(block, field))
    }

    /// Hold `field` as block `block`'s offset.
    fn hold_field(&mut self, block: (i32, i32), field: drawn::BlockField) -> Tile {
        self.next_tile += 1;
        let tile = Tile {
            generation: self.next_tile,
            offset: Arc::new(field.offset),
            weight: Arc::new(field.weight),
            bands: Arc::new(field.bands),
        };
        self.fields.insert(block, tile.clone());
        tile
    }

    /// How many blocks the near offset reaches from the viewer's, each way.
    pub(crate) fn reach(&self) -> u8 {
        // LINT-OK: a knob of 1 to 6.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let reach = self.knobs.get(Knob::NearBlocks).round() as u8;
        reach
    }

    /// Work out the offsets of the blocks round the viewer's that lack one, a few a frame, and
    /// forget those far from it. The ring of blocks just past the near ones is worked out too,
    /// on a thread of its own where there is one, so a block the viewer comes near has its
    /// offset already; the near blocks lacking one get theirs this frame, a few at most, as
    /// they always have.
    pub(crate) fn keep_fields(&mut self, store: &Arc<RetailDatStore>) {
        self.keep_fields_from(Some(store));
    }

    /// [`Self::keep_fields`], with the pins read from `store` where there is one.
    fn keep_fields_from(&mut self, store: Option<&Arc<RetailDatStore>>) {
        if !self.active {
            return;
        }
        let reach = i32::from(self.reach());
        let (vx, vy) = self.viewer;
        self.fields
            .retain(|(x, y), _| (x - vx).abs() <= reach + 1 && (y - vy).abs() <= reach + 1);
        self.maker
            .pins
            .retain(|(x, y), _| (x - vx).abs() <= reach + 2 && (y - vy).abs() <= reach + 2);
        self.take_worked_fields(false);
        let ring = |d: i32| {
            (vx - d..=vx + d)
                .flat_map(move |x| (vy - d..=vy + d).map(move |y| (x, y)))
                .filter(|b| (0..255).contains(&b.0) && (0..255).contains(&b.1))
        };
        let distance = |(x, y): &(i32, i32)| (x - vx).abs().max((y - vy).abs());
        let mut near: Vec<(i32, i32)> = ring(reach)
            .filter(|b| !self.fields.contains_key(b))
            .collect();
        near.sort_by_key(distance);
        let mut ahead: Vec<(i32, i32)> = ring(reach + 1)
            .filter(|b| distance(b) > reach && !self.fields.contains_key(b))
            .collect();
        ahead.sort_by_key(distance);
        if !self.worker_tried {
            self.worker_tried = true;
            self.worker = FieldWorker::start(store.cloned());
        }
        let (Some(world), true) = (self.world.clone(), self.worker.is_some()) else {
            // No thread: the near blocks now, and one block ahead on a frame that needed none.
            let one_ahead = near.is_empty().then(|| ahead.first().copied()).flatten();
            near.truncate(FIELDS_A_FRAME);
            for b in near.into_iter().chain(one_ahead) {
                let _ = self.field(store.map(AsRef::as_ref), b);
            }
            return;
        };
        if let Some(w) = self.worker.as_mut() {
            for &b in near.iter().chain(&ahead) {
                if w.asked.insert(b) {
                    let job = FieldJob {
                        generation: self.field_generation,
                        block: b,
                        world: Arc::clone(&world),
                        knobs: self.knobs.clone(),
                    };
                    if w.jobs.send(job).is_err() {
                        w.asked.remove(&b);
                    }
                }
            }
        }
        // The near blocks lacking an offset are waited for, as many as the frame works out.
        for b in near.into_iter().take(FIELDS_A_FRAME) {
            while !self.fields.contains_key(&b) && self.take_worked_fields(true) {}
            if !self.fields.contains_key(&b) {
                // The thread is gone: worked out here instead.
                self.worker = None;
                let _ = self.field(store.map(AsRef::as_ref), b);
            }
        }
    }

    /// Hold the offsets the thread has worked out: those it has now, or when `wait`, the next
    /// one too, waiting for it. Whether the thread is still there to ask.
    fn take_worked_fields(&mut self, wait: bool) -> bool {
        let Some(w) = self.worker.as_mut() else {
            return false;
        };
        let mut done = Vec::new();
        let mut alive = true;
        if wait {
            match w.done.recv() {
                Ok(d) => done.push(d),
                Err(_) => alive = false,
            }
        }
        loop {
            match w.done.try_recv() {
                Ok(d) => done.push(d),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    alive = false;
                    break;
                }
            }
        }
        let reach = i32::from(self.reach()) + 1;
        let (vx, vy) = self.viewer;
        for d in done {
            if d.generation != self.field_generation {
                continue;
            }
            if let Some(w) = self.worker.as_mut() {
                w.asked.remove(&d.block);
            }
            let kept = (d.block.0 - vx).abs() <= reach && (d.block.1 - vy).abs() <= reach;
            if kept && !self.fields.contains_key(&d.block) {
                self.hold_field(d.block, d.field);
            }
        }
        alive
    }

    /// The offset of block `b`, when it is one the remaster draws: one within the near reach of
    /// the viewer's.
    fn near_tile(&self, b: (i32, i32)) -> Option<&Tile> {
        let reach = i32::from(self.reach());
        ((b.0 - self.viewer.0).abs() <= reach && (b.1 - self.viewer.1).abs() <= reach)
            .then(|| self.fields.get(&b))
            .flatten()
    }

    /// The near offsets the remaster draws, for the viewer's block and the blocks round it.
    pub(crate) fn near_tiles(&self) -> Vec<rm::DrawnTile> {
        self.fields
            .iter()
            .filter(|(b, _)| self.near_tile(**b).is_some())
            .filter_map(|(&(bx, by), t)| {
                Some(rm::DrawnTile {
                    block: (u16::try_from(bx).ok()? << 8) | u16::try_from(by).ok()?,
                    generation: t.generation,
                    offset: Arc::clone(&t.offset),
                    weight: Arc::clone(&t.weight),
                    bands: Arc::clone(&t.bands),
                })
            })
            .collect()
    }

    /// The knobs as the remaster draws the ground with them.
    pub(crate) fn drawn_knobs(&self) -> rm::DrawnKnobs {
        let k = &self.knobs;
        rm::DrawnKnobs {
            detail: k.get(Knob::Detail),
            cliff_fade: self.cliff_shelves.fade(k),
            micro: (k.get(Knob::Micro), k.get(Knob::MicroScale)),
            level: k
                .on(Knob::Level)
                .then(|| (k.get(Knob::LevelRadius), k.get(Knob::LevelFade))),
            terraces: k.on(Knob::Terraces).then(|| {
                (
                    k.get(Knob::TerraceBand),
                    k.get(Knob::TerraceCap),
                    k.get(Knob::TerraceFrom),
                )
            }),
            morph: (k.get(Knob::MorphStart), k.get(Knob::MorphEnd)),
            far: k.on(Knob::Far).then(|| {
                (
                    k.get(Knob::FarRound),
                    k.get(Knob::FarDetail),
                    k.get(Knob::FarDetailScale),
                    k.get(Knob::Horizon),
                )
            }),
            haze: k.get(Knob::Haze),
            clouds: (k.on(Knob::Sky) && k.on(Knob::Clouds)).then(|| rm::DrawnClouds {
                cover: k.get(Knob::CloudCover),
                height: k.get(Knob::CloudHeight),
                depth: k.get(Knob::CloudDepth),
                scale: k.get(Knob::CloudScale),
                shadows: k.get(Knob::CloudShadows),
            }),
            water: k.on(Knob::Water).then(|| k.get(Knob::BedSlope)),
            slope: k.on(Knob::Slope).then(|| rm::DrawnSlope {
                scree: (k.get(Knob::ScreeFrom), k.get(Knob::ScreeBlend)),
                rock: (k.get(Knob::RockFrom), k.get(Knob::RockBlend)),
                strength: k.get(Knob::SlopeStrength),
                smooth: k.get(Knob::SlopeSmooth),
                on_snow: k.get(Knob::SlopeOnSnow),
            }),
            bank: (k.get(Knob::BankGreen), k.get(Knob::ShoreWet)),
        }
    }

    /// The knobs the ground is drawn with while no offset is laid: on a grid finer than a land
    /// cell, the water over its bed, and the far ground, the air over it and the clouds' shadows
    /// as on the default grid, the far ground keeping none of the rounding and laying no eroded
    /// relief, as the near ground lays none; otherwise the defaults.
    pub(crate) fn unlaid_knobs(&self) -> rm::DrawnKnobs {
        let mut out = rm::DrawnKnobs {
            water: self.bed_without_offset(),
            ..rm::DrawnKnobs::default()
        };
        if self.bed_only && self.world.is_some() {
            let k = self.drawn_knobs();
            out.far = k
                .far
                .map(|(_, _, scale, horizon)| (0.0, 0.0, scale, horizon));
            out.haze = k.haze;
            out.clouds = k.clouds;
        }
        out
    }

    /// How far the ground is drawn, while it is drawn past the blocks held: with the offset, or
    /// on a grid finer than a land cell, which lays none.
    pub(crate) fn horizon(&self) -> Option<f32> {
        let laid = self.active || (self.bed_only && self.world.is_some());
        (laid && self.knobs.on(Knob::Far)).then(|| self.knobs.get(Knob::Horizon))
    }

    /// The near offset at global `(x, y)`, with `kept` of its rock bands ([`drawn::bands_kept`]),
    /// from the block's offset where the remaster draws one; nought elsewhere.
    fn near_at(&self, x: f32, y: f32, kept: f32) -> f32 {
        let (bx, by) = (
            dereth_primitives::num::floor_to_i32(x / BLOCK_METERS),
            dereth_primitives::num::floor_to_i32(y / BLOCK_METERS),
        );
        // LINT-OK: block coordinates, far inside f32's exact range.
        #[allow(clippy::cast_precision_loss)]
        self.near_tile((bx, by)).map_or(0.0, |t| {
            drawn::with_bands(
                &t.offset,
                &t.bands,
                x - bx as f32 * BLOCK_METERS,
                y - by as f32 * BLOCK_METERS,
                kept,
            )
        })
    }

    /// How much of the rock bands is drawn `dist` meters from the eye.
    fn bands_kept(&self, dist: f32) -> f32 {
        drawn::bands_kept(dist, self.cliff_shelves.fade(&self.knobs))
    }

    /// How much of the rock bands what stands still on the ground (scenery and its lamps) is
    /// lifted onto: all of them while they are drawn everywhere, none otherwise. Its lift is
    /// worked out once, not as the eye moves, so with the bands far off only it stands on the face
    /// as the face is drawn near the eye.
    fn bands_kept_still(&self) -> f32 {
        if self.cliff_shelves == drawn::CliffShelves::On {
            1.0
        } else {
            0.0
        }
    }

    /// The water as the ground lays it, while it is drawn as water.
    fn water(&self) -> Option<drawn::Water<'_>> {
        let world = self.world.as_deref()?;
        self.knobs.on(Knob::Water).then(|| drawn::Water {
            shore: drawn::shore::Shore {
                side: world.side,
                grid: world.grid,
                heights: &world.heights,
                words: &world.words,
                field: &world.water,
                cuts: &world.cuts,
            },
            slope: self.knobs.get(Knob::BedSlope),
        })
    }

    /// How much of the shift a thing `above` meters over retail's ground keeps: all of it on the
    /// ground, fading out from one height to the next.
    fn keep(&self, above: f32) -> f32 {
        1.0 - smoothstep(
            self.knobs.get(Knob::ShiftFade),
            self.knobs
                .get(Knob::ShiftGone)
                .max(self.knobs.get(Knob::ShiftFade)),
            above,
        )
    }

    /// How far a thing standing at global `(x, y)` and height `z` is drawn above where physics
    /// puts it, `far` of the way given way to the far ground: the offset averaged over its
    /// stance, `kept` of the rock bands in it, faded out as it stands higher over retail's ground,
    /// and never under the drawn ground there, the floor of the water's banks included. A thing
    /// retail sinks into its water stays as deep as retail sinks it, where the water's bed is drawn.
    fn shift(&self, world: &World, (x, y, z): (f32, f32, f32), (far, kept): (f32, f32)) -> f32 {
        self.shift_with(world, (x, y, z), (far, kept), &mut |x, y, kept| {
            drawn::body_offset(|x, y| self.near_at(x, y, kept), x, y, &self.knobs)
        })
    }

    /// [`Self::shift`], the near ground's offset averaged over the stance at `(x, y)` with `kept`
    /// of the rock bands given by `near`.
    fn shift_with(
        &self,
        world: &World,
        (x, y, z): (f32, f32, f32),
        (far, kept): (f32, f32),
        near: &mut dyn FnMut(f32, f32, f32) -> f32,
    ) -> f32 {
        let p = Point::at(world, x, y);
        let keep = self.keep(z - p.retail);
        if keep <= 0.0 {
            return 0.0;
        }
        let near = if far < 1.0 { near(x, y, kept) } else { 0.0 };
        let ground = drawn::drawn_at(&p, x, y, near, far, self.water().as_ref(), &self.knobs);
        drawn::shift(drawn::held_from(z, p.retail), ground, keep)
    }

    /// A number for what the near ground's offset round render-space `at` is worked out from:
    /// the offsets of its block and the blocks round it, the knobs, and where render space lies.
    /// It changes whenever any of them does.
    pub(crate) fn near_key(&self, at: Vec3) -> u64 {
        use std::hash::{Hash, Hasher};
        let (x, y) = (at.x + self.global.0, at.y + self.global.1);
        let block = (
            dereth_primitives::num::floor_to_i32(x / BLOCK_METERS),
            dereth_primitives::num::floor_to_i32(y / BLOCK_METERS),
        );
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.field_generation.hash(&mut h);
        self.knobs_serial.hash(&mut h);
        self.global.0.to_bits().hash(&mut h);
        self.global.1.to_bits().hash(&mut h);
        for x in block.0 - 1..=block.0 + 1 {
            for y in block.1 - 1..=block.1 + 1 {
                self.near_tile((x, y)).map(|t| t.generation).hash(&mut h);
            }
        }
        h.finish()
    }

    /// [`Self::shift_at`] for a thing that stays where it stands: the near ground's offset under
    /// it, the slow part, is kept in `kept` with what it was worked out from (`near`, its
    /// [`Self::near_key`], and how much of the rock bands it holds), and worked out again only
    /// once that changes. The rest follows the eye frame by frame, as it does for anything.
    pub(crate) fn still_shift_at(
        &self,
        at: Vec3,
        near: u64,
        kept: &mut Option<(u64, u32, f32)>,
    ) -> f32 {
        if !self.active || !self.knobs.on(Knob::BodyShift) {
            return 0.0;
        }
        let Some(world) = self.world.as_ref() else {
            return 0.0;
        };
        let (x, y) = (at.x + self.global.0, at.y + self.global.1);
        let retail = Point::at(world.as_ref(), x, y).retail;
        let eye = self.eye;
        let dist =
            ((at.x - eye.x).powi(2) + (at.y - eye.y).powi(2) + (retail - eye.z).powi(2)).sqrt();
        let far = drawn::morph(dist, &self.knobs);
        let bands = self.bands_kept(dist);
        self.shift_with(world, (x, y, at.z), (far, bands), &mut |x, y, bands| {
            if let Some((key, held, offset)) = *kept {
                if key == near && held == bands.to_bits() {
                    return offset;
                }
            }
            let offset = drawn::body_offset(|x, y| self.near_at(x, y, bands), x, y, &self.knobs);
            *kept = Some((near, bands.to_bits(), offset));
            offset
        })
    }

    /// How far a thing standing at render-space `at` is drawn above where physics puts it, given
    /// way to the far ground with its distance from the eye. Nought while the offset is not
    /// drawn.
    pub(crate) fn shift_at(&self, at: Vec3) -> f32 {
        if !self.active || !self.knobs.on(Knob::BodyShift) {
            return 0.0;
        }
        let Some(world) = self.world.as_ref() else {
            return 0.0;
        };
        let (x, y) = (at.x + self.global.0, at.y + self.global.1);
        let retail = Point::at(world.as_ref(), x, y).retail;
        let eye = self.eye;
        let dist =
            ((at.x - eye.x).powi(2) + (at.y - eye.y).powi(2) + (retail - eye.z).powi(2)).sqrt();
        let far = drawn::morph(dist, &self.knobs);
        let kept = self.bands_kept(dist);
        self.shift(world, (x, y, at.z), (far, kept))
    }

    /// How far server object `o` is drawn above where physics puts it: outdoors, as a body
    /// standing where it stands ([`stance`]) is; nought indoors.
    pub(crate) fn object_lift(
        &self,
        ws: &dereth_client_runtime::world_state::WorldState,
        o: &dereth_client_runtime::world_state::WorldObject,
    ) -> f32 {
        if ws
            .object_draw_cell(o)
            .is_some_and(dereth_physics::landdefs::is_outdoors)
        {
            self.shift_at(stance(ws, o))
        } else {
            0.0
        }
    }

    /// How far a piece of scenery standing at global `(x, y)` and height `z` is drawn above where
    /// it stands: on the near ground, and on the far ground. The remaster mixes the two by the
    /// piece's distance from the eye as the ground mixes them. Nought while the offset is not
    /// drawn.
    pub(crate) fn lifts(&self, x: f32, y: f32, z: f32) -> [f32; 2] {
        if !self.active || !self.knobs.on(Knob::BodyShift) {
            return [0.0; 2];
        }
        let Some(world) = self.world.as_ref() else {
            return [0.0; 2];
        };
        let kept = self.bands_kept_still();
        let near = self.shift(world, (x, y, z), (0.0, kept));
        let far = if self.knobs.on(Knob::Far) {
            self.shift(world, (x, y, z), (1.0, kept))
        } else {
            near
        };
        [near, far]
    }

    /// A number for what block `block`'s scenery is lifted by: it changes whenever the offsets
    /// its lifts are worked out from do. Nought while the offset is not drawn.
    pub(crate) fn lifts_key(&self, block: (i32, i32)) -> u64 {
        use std::hash::{Hash, Hasher};
        if !self.active {
            return 0;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.field_generation.hash(&mut h);
        self.knobs.on(Knob::Far).hash(&mut h);
        self.bands_kept_still().to_bits().hash(&mut h);
        for k in [Knob::Water, Knob::BedSlope] {
            self.knobs.get(k).to_bits().hash(&mut h);
        }
        for x in block.0 - 1..=block.0 + 1 {
            for y in block.1 - 1..=block.1 + 1 {
                self.near_tile((x, y)).map(|t| t.generation).hash(&mut h);
            }
        }
        h.finish() | 1
    }

    /// How far the player's body `c` is drawn above where it is drawn between its ticks: outdoors,
    /// by the ground under it where it is drawn ([`drawn_feet`]); nought indoors.
    pub(crate) fn body_lift(&self, c: &dereth_client_runtime::character::Character) -> f32 {
        if dereth_physics::landdefs::is_outdoors(c.position().cell) {
            self.shift_at(drawn_feet(c))
        } else {
            0.0
        }
    }

    /// Where the frame is drawn from for the camera at `eye` following the player's body `body`,
    /// if any: moved by [`Self::camera_offset`] from the feet where the body is drawn
    /// ([`drawn_feet`]).
    pub(crate) fn eye_over(
        &self,
        mut eye: Frame,
        body: Option<&dereth_client_runtime::character::Character>,
    ) -> Frame {
        let offset = self.camera_offset(eye.origin, body.map(drawn_feet));
        eye.origin = Vec3::new(
            eye.origin.x + offset.x,
            eye.origin.y + offset.y,
            eye.origin.z + offset.z,
        );
        eye
    }

    /// How far the camera at render-space `eye` is drawn from where it stands, `body` the feet
    /// (render space, where the body is drawn: [`drawn_feet`]) of the body it follows, if any: it
    /// rises as the body does, is drawn in front of the drawn ground where the ground rises
    /// between it and the body, and never closer to the ground than the camera's clearance.
    pub(crate) fn camera_offset(&self, eye: Vec3, body: Option<Vec3>) -> Vec3 {
        if !self.active || !self.knobs.on(Knob::BodyShift) || self.world.is_none() {
            return Vec3::ZERO;
        }
        let clearance = self.knobs.get(Knob::CameraClearance) + self.knobs.get(Knob::Micro);
        let rise = match body {
            Some(b) => self.shift_at(b),
            None => {
                let (x, y) = (eye.x + self.global.0, eye.y + self.global.1);
                let kept = self.bands_kept(0.0);
                drawn::body_offset(|x, y| self.near_at(x, y, kept), x, y, &self.knobs)
            }
        };
        let mut at = Vec3::new(eye.x, eye.y, eye.z + rise);
        if let Some(b) = body {
            let pivot = Vec3::new(b.x, b.y, b.z + rise + CAMERA_PIVOT);
            let boom = Vec3::new(at.x - pivot.x, at.y - pivot.y, at.z - pivot.z);
            let length = (boom.x * boom.x + boom.y * boom.y + boom.z * boom.z).sqrt();
            // LINT-OK: a boom of a few dozen meters, in quarter meters.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let steps = ((length / BOOM_STEP).ceil() as u32).clamp(1, 256);
            let along = |t: f32| {
                Vec3::new(
                    pivot.x + boom.x * t,
                    pivot.y + boom.y * t,
                    pivot.z + boom.z * t,
                )
            };
            for k in 1..=steps {
                // LINT-OK: a step count, at most 256.
                #[allow(clippy::cast_precision_loss)]
                let t = k as f32 / steps as f32;
                let q = along(t);
                if self
                    .ground_at(q.x, q.y)
                    .is_some_and(|g| q.z < g + clearance)
                {
                    // LINT-OK: as above.
                    #[allow(clippy::cast_precision_loss)]
                    let back = (k - 1) as f32 / steps as f32;
                    at = along(back);
                    break;
                }
            }
        }
        if let Some(g) = self.ground_at(at.x, at.y) {
            at.z = at.z.max(g + clearance);
        }
        Vec3::new(at.x - eye.x, at.y - eye.y, at.z - eye.z)
    }

    /// The most the drawn ground's fine relief rises over [`Self::ground_at`]: its bumps, and its
    /// terraces where they are drawn. Nought while the offset is not drawn.
    pub(crate) fn fine_relief(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        let k = &self.knobs;
        let terraces = if k.on(Knob::Terraces) {
            k.get(Knob::TerraceCap)
        } else {
            0.0
        };
        k.get(Knob::Micro) + terraces
    }

    /// The drawn ground's height at render-space `(x, y)`, without its fine relief: retail's,
    /// with the near offset (or the far one, by the distance from the eye), the water's bed and
    /// the floor of its banks. `None` before the world's vertices are read.
    pub(crate) fn ground_at(&self, x: f32, y: f32) -> Option<f32> {
        let world = self.world.as_ref()?;
        let (gx, gy) = (x + self.global.0, y + self.global.1);
        let p = Point::at(world.as_ref(), gx, gy);
        if !self.active {
            return Some(p.retail);
        }
        let dist =
            ((x - self.eye.x).powi(2) + (y - self.eye.y).powi(2) + (p.retail - self.eye.z).powi(2))
                .sqrt();
        let far = drawn::morph(dist, &self.knobs);
        let near = self.near_at(gx, gy, self.bands_kept(dist));
        Some(drawn::drawn_at(&p, gx, gy, near, far, self.water().as_ref(), &self.knobs).height)
    }
}

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    if hi <= lo {
        return if x >= hi { 1.0 } else { 0.0 };
    }
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl super::SceneDraw {
    /// Where the remaster draws the rock bands on unwalkable ground, from its next frame on:
    /// nowhere, far from the eye only, or everywhere the near ground is drawn.
    pub fn set_remaster_cliff_shelves(&mut self, shelves: drawn::CliffShelves) {
        self.remaster_ground.cliff_shelves = shelves;
    }

    /// Where the remaster draws the rock bands on unwalkable ground.
    #[must_use]
    pub fn remaster_cliff_shelves(&self) -> drawn::CliffShelves {
        self.remaster_ground.cliff_shelves
    }

    /// The remaster's ground's upkeep for this frame: the world's vertices, whether the offset
    /// is drawn, and the near blocks' offsets.
    ///
    /// It runs before the frame's re-centre, so [`Self::place_remaster_ground`] runs again after
    /// it.
    pub(super) fn remaster_ground_step(
        &mut self,
        ws: &super::WorldState,
        store: &Arc<RetailDatStore>,
    ) {
        let wanted = self.remaster_ground_wanted();
        self.remaster_ground.step(
            wanted,
            self.cfg.stream_budget.is_none(),
            store,
            &self.land.table,
            self.land.region.land_defs.land_grid(),
        );
        self.place_remaster_ground(ws);
        self.remaster_ground.keep_fields(store);
        self.remaster_far_step(wanted.0, store);
    }

    /// Where the remaster's ground stands this frame: the world's origin in render space, the
    /// viewer's block and the eye, as the window holds the blocks now. A re-centre moves the
    /// blocks' origins, so this runs again after one; otherwise the frame that crosses into the
    /// next block reads the ground a block away.
    pub(super) fn place_remaster_ground(&mut self, ws: &super::WorldState) {
        if let Some((&(bx, by), b)) = self.blocks.iter().next() {
            // LINT-OK: block coordinates, far inside f32's exact range.
            #[allow(clippy::cast_precision_loss)]
            {
                self.remaster_ground.global = (
                    bx as f32 * BLOCK_METERS - b.origin.0,
                    by as f32 * BLOCK_METERS - b.origin.1,
                );
            }
        }
        if let Some(v) = ws.streamer.window.viewer_block() {
            self.remaster_ground.viewer = v;
        }
        self.remaster_ground.eye = ws.camera.position;
    }

    /// The far trees' and the forest cover's upkeep for this frame: while the ground is drawn as
    /// a grid, the trees with far pictures, retail's own and an art pack's whose trees are drawn;
    /// the forest cover with such a pack.
    fn remaster_far_step(&mut self, grid: bool, store: &Arc<RetailDatStore>) {
        use dereth_terrain::land::drawn::Knob;
        if grid
            && self.remaster_retail_far.is_none()
            && self.remaster_ground.knobs().on(Knob::FarTrees)
        {
            self.remaster_retail_far = Some(super::far_retail::RetailFar::start(
                Arc::clone(store),
                Arc::new((*self.land.region).clone()),
            ));
        }
        if let Some(r) = self.remaster_retail_far.as_deref() {
            r.observe();
        }
        let view = self.remaster_view.get_mut();
        let pack = view
            .pack
            .as_ref()
            .filter(|_| {
                view.packs
                    .models(dereth_remaster::assets::pack::Category::Tree)
            })
            .map(|p| Arc::clone(p.pack()));
        let trees = super::far_retail::tree_set(
            &mut self.remaster_far_ids,
            pack.as_deref(),
            self.remaster_retail_far.as_deref(),
        );
        let ground = &self.remaster_ground;
        let land = ground.world().map(|(w, serial)| (Arc::clone(w), serial));
        let eye = (
            ground.eye.x + ground.global.0,
            ground.eye.y + ground.global.1,
        );
        let region = || Arc::new((*self.land.region).clone());
        self.remaster_far.step(
            grid,
            trees,
            pack.as_ref(),
            land,
            ground.knobs(),
            store,
            &region,
            &self.land.table,
            eye,
        );
    }
}

impl super::WorldScene {
    /// Wait for the far trees and forest cover the remaster draws to be worked out where they are
    /// being worked out, and for which of retail's objects are trees: for a capture that has to
    /// draw them from its first frames. Their pictures are made on the device over the frames
    /// after this.
    pub fn wait_for_remaster_far_trees(&mut self) {
        self.draw.remaster_ground.wait_for_world();
        if let Some(r) = self.draw.remaster_retail_far.as_ref() {
            r.wait();
        }
        self.draw.remaster_far.wait();
    }

    /// Wait for the world's landscape vertices the remaster's ground is drawn from, where they
    /// are being read: for a capture that has to draw it from its first frames.
    pub fn wait_for_remaster_ground(&mut self) {
        self.draw.remaster_ground.wait_for_world();
    }

    /// Whether the remaster draws its ground's offset, and what stands on the ground on it.
    #[must_use]
    pub fn remaster_ground_active(&self) -> bool {
        self.draw.remaster_ground.active
    }

    /// The remaster's ground's height at render-space `(x, y)`, without its fine relief, once
    /// the world's vertices are read.
    #[must_use]
    pub fn remaster_ground_at(&self, x: f32, y: f32) -> Option<f32> {
        self.draw.remaster_ground.ground_at(x, y)
    }

    /// The most the remaster's ground's fine relief rises over
    /// [`Self::remaster_ground_at`], which a ring under a selection is laid over.
    #[must_use]
    pub fn remaster_fine_relief(&self) -> f32 {
        self.draw.remaster_ground.fine_relief()
    }

    /// How far a thing at render-space `at` is drawn above where physics puts it, on the
    /// remaster's ground.
    #[must_use]
    pub fn remaster_shift_at(&self, at: Vec3) -> f32 {
        self.draw.remaster_ground.shift_at(at)
    }

    /// How far a placement standing at render-space `at` is drawn above it on the remaster's
    /// ground, near and far (see [`RemasterGround::lifts`]).
    #[must_use]
    pub fn remaster_lifts_at(&self, at: Vec3) -> [f32; 2] {
        let g = &self.draw.remaster_ground;
        g.lifts(at.x + g.global.0, at.y + g.global.1, at.z)
    }

    /// How far the player's body is drawn above where it is drawn between its ticks on the
    /// remaster's ground, as the remaster is handed it; `None` without a body.
    #[must_use]
    pub fn remaster_body_lift(&self) -> Option<f32> {
        let c = self.world.character.as_ref()?;
        Some(self.draw.remaster_ground.body_lift(c))
    }

    /// How far server object `id` is drawn above where physics puts it on the remaster's
    /// ground, as the remaster is handed it; `None` for an object not in the world.
    #[cfg(feature = "test-support")]
    #[must_use]
    pub fn remaster_object_lift(&self, id: dereth_primitives::ObjectId) -> Option<f32> {
        let o = self.world.objects.get(&id)?;
        Some(self.draw.remaster_ground.object_lift(&self.world, o))
    }

    /// The remaster's ground's knobs.
    #[must_use]
    pub fn remaster_ground_knobs(&self) -> &Knobs {
        self.draw.remaster_ground.knobs()
    }

    /// Draw the remaster's ground with `knobs` from the next frame.
    pub fn set_remaster_ground_knobs(&mut self, knobs: Knobs) {
        self.draw.remaster_ground.set_knobs(knobs);
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental: the remaster's drawn ground)
    use std::collections::BTreeMap;

    use super::*;

    impl RemasterGround {
        /// Wait for every offset asked of the thread.
        fn wait_for_asked(&mut self) {
            while self.worker.as_ref().is_some_and(|w| !w.asked.is_empty()) {
                if !self.take_worked_fields(true) {
                    break;
                }
            }
        }
    }

    /// A world of rolling grassland, no water, and the ground drawn about block `(100, 100)`.
    fn ground() -> RemasterGround {
        let mut heights = vec![0.0f32; WORLD_SIDE * WORLD_SIDE];
        for (k, h) in heights.iter_mut().enumerate() {
            // LINT-OK: vertex indices, far inside f32's exact range.
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = ((k % WORLD_SIDE) as f32, (k / WORLD_SIDE) as f32);
            use dereth_primitives::num::math::{cosf, sinf};
            *h = 40.0 + 9.0 * sinf(x * 0.37) * cosf(y * 0.23) + 3.0 * sinf(x * 1.7 + y);
        }
        // Grassland everywhere.
        let words = vec![1u16 << 2; WORLD_SIDE * WORLD_SIDE];
        let water = drawn::shore::held(&drawn::shore::water_field(WORLD_SIDE, &heights, &words));
        RemasterGround {
            world: Some(Arc::new(World::on_default_grid(heights, words, water))),
            active: true,
            viewer: (100, 100),
            ..RemasterGround::default()
        }
    }

    /// A world of four vertices: enough to be the world's vertices taken.
    fn tiny_world() -> World {
        World {
            grid: LandGrid::DEFAULT,
            side: 2,
            heights: Arc::new(vec![0.0; 4]),
            words: Arc::new(vec![1u16 << 2; 4]),
            water: Arc::new(vec![[0, 0]; 4]),
            cuts: Arc::new(vec![0]),
        }
    }

    /// **An offline run or a capture draws the far ground from its second frame**: the world's
    /// vertices are read beside its first frame, and the frame after it waits for them, so a
    /// block near the eye not yet built is never a hole in the ground with the sky showing
    /// through. While the landscape streams within a budget the frames go on without them until
    /// they are ready.
    #[test]
    fn an_offline_run_or_a_capture_waits_for_the_worlds_vertices_on_its_second_frame() {
        for at_once in [true, false] {
            let mut g = RemasterGround::default();
            let (open, opened) = mpsc::channel::<()>();
            let read = move || {
                let _ = opened.recv();
                tiny_world()
            };
            g.ask_for_world(at_once, read);
            assert!(
                g.world().is_none(),
                "the first frame goes on while they are read"
            );
            drop(open);
            g.ask_for_world(at_once, || unreachable!("read once"));
            if at_once {
                assert!(g.world().is_some(), "the second frame waits for them");
            } else {
                g.wait_for_world();
                assert!(g.world().is_some(), "taken once read");
            }
        }
    }

    /// **The far ground and the air over it are the same on a finer land grid**: the ground is
    /// drawn to the same horizon, so the camera sees as far, and the haze is spread over the same
    /// distance at the same thickness, with the clouds' shadows the same; only the offset's own
    /// rounding and relief, which a finer grid does not lay, are left out.
    #[test]
    fn the_far_ground_and_its_air_are_the_same_on_a_finer_grid() {
        let default = RemasterGround {
            world: Some(Arc::new(tiny_world())),
            active: true,
            ..RemasterGround::default()
        };
        let finer = RemasterGround {
            world: Some(Arc::new(World {
                grid: LandGrid::with_steps(3, 4.0),
                ..tiny_world()
            })),
            bed_only: true,
            grid: LandGrid::with_steps(3, 4.0),
            ..RemasterGround::default()
        };
        assert!(default.horizon().is_some());
        assert_eq!(finer.horizon(), default.horizon(), "drawn as far");
        let (laid, unlaid) = (default.drawn_knobs(), finer.unlaid_knobs());
        let (_, _, scale, horizon) = laid.far.expect("a far ground");
        assert_eq!(
            unlaid.far,
            Some((0.0, 0.0, scale, horizon)),
            "no rounding or relief"
        );
        assert_eq!(
            unlaid.haze.to_bits(),
            laid.haze.to_bits(),
            "the air as thick"
        );
        assert_eq!(unlaid.clouds, laid.clouds, "the clouds' shadows");
        assert_eq!(
            unlaid.water,
            finer.bed_without_offset(),
            "the water over its bed"
        );

        // Before the world's vertices are read, and on the default grid without the offset, the
        // ground is drawn across the blocks held alone.
        let unread = RemasterGround {
            bed_only: true,
            ..RemasterGround::default()
        };
        assert_eq!(unread.horizon(), None);
        assert_eq!(unread.unlaid_knobs().far, None);
        let without_offset = RemasterGround {
            world: Some(Arc::new(tiny_world())),
            ..RemasterGround::default()
        };
        assert_eq!(without_offset.horizon(), None);
        assert_eq!(without_offset.unlaid_knobs(), rm::DrawnKnobs::default());
    }

    /// The offsets held, by block.
    fn offsets(g: &RemasterGround) -> BTreeMap<(i32, i32), (Vec<f32>, Vec<f32>)> {
        g.fields
            .iter()
            .map(|(b, t)| (*b, ((*t.offset).clone(), (*t.weight).clone())))
            .collect()
    }

    /// **The drawn ground's offsets worked out on their own thread are the frame's own**: the
    /// near blocks have theirs from the frame that first wants them, as the frame would work
    /// them out, and the ring past them, worked out ahead, matches too.
    #[test]
    fn offsets_worked_out_ahead_on_a_thread_are_those_the_frame_works_out() {
        let mut threaded = ground();
        let mut here = ground();
        // Never started: the frame works every offset out itself.
        here.worker_tried = true;
        let reach = i32::from(threaded.reach());
        let near = |g: &RemasterGround| {
            (100 - reach..=100 + reach)
                .flat_map(|x| (100 - reach..=100 + reach).map(move |y| (x, y)))
                .filter(|b| g.fields.contains_key(b))
                .count()
        };
        threaded.keep_fields_from(None);
        here.keep_fields_from(None);
        assert!(threaded.worker.is_some(), "a thread started");
        // The thread may have finished more of them while the frame waited for its own.
        assert!(
            near(&threaded) >= near(&here),
            "the frame that wants them has at least as many near offsets as it works out"
        );
        // Every block out to the ring past the near ones, for both.
        threaded.wait_for_asked();
        for _ in 0..200 {
            here.keep_fields_from(None);
        }
        let (a, b) = (offsets(&threaded), offsets(&here));
        assert_eq!(
            a.len(),
            (2 * reach as usize + 3).pow(2),
            "the near blocks and the ring past them"
        );
        assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
        assert!(a == b, "every offset the thread worked out is the frame's");
        assert!(
            a.values().any(|(o, _)| o.iter().any(|v| v.abs() > 1e-3)),
            "the ground is drawn off retail's somewhere"
        );
    }

    /// **Offsets worked out under knobs since thrown away are not held**: new knobs that change
    /// the offsets drop what the thread was still working out under the old ones.
    #[test]
    fn offsets_worked_out_under_old_knobs_are_dropped() {
        let mut g = ground();
        g.keep_fields_from(None);
        let mut knobs = g.knobs.clone();
        knobs.set(Knob::WalkCap, g.knobs.get(Knob::WalkCap) * 0.5 + 0.01);
        g.set_knobs(knobs);
        assert!(g.fields.is_empty());
        g.keep_fields_from(None);
        g.wait_for_asked();
        let mut fresh = ground();
        fresh.worker_tried = true;
        fresh.set_knobs(g.knobs.clone());
        for _ in 0..200 {
            fresh.keep_fields_from(None);
        }
        assert!(offsets(&g) == offsets(&fresh));
    }

    /// **Something standing still keeps the ground under it**: an animated static's lift, its
    /// near ground's offset kept from the frame before, is the lift worked out afresh, wherever
    /// the eye goes; the kept offset is used as it stands while what it was worked out from
    /// stands (a stand-in kept for it comes back), and worked out again once the offsets round it
    /// change.
    #[test]
    fn something_standing_still_keeps_the_ground_under_it_until_the_ground_changes() {
        let mut g = ground();
        g.keep_fields_from(None);
        g.wait_for_asked();
        for _ in 0..200 {
            g.keep_fields_from(None);
        }
        let (x, y) = (100.0 * 192.0 + 37.0, 100.0 * 192.0 + 61.0);
        // Standing on retail's ground, as a placed static does.
        let z = Point::at(g.world.as_deref().expect("a world"), x, y).retail;
        let at = Vec3::new(x, y, z);
        let near = g.near_key(at);
        let mut kept = None;
        let mut moved_any = false;
        for eye in [
            Vec3::new(at.x - 4.0, at.y, 46.0),
            Vec3::new(at.x - 40.0, at.y + 30.0, 60.0),
            Vec3::new(at.x + 500.0, at.y, 80.0),
            Vec3::new(at.x + 3000.0, at.y, 80.0),
        ] {
            g.eye = eye;
            let afresh = g.shift_at(at);
            let still = g.still_shift_at(at, near, &mut kept);
            assert_eq!(
                still.to_bits(),
                afresh.to_bits(),
                "the same lift with the eye at {eye:?}"
            );
            moved_any |= afresh.abs() > 1e-4;
        }
        assert!(moved_any, "the ground lifts it somewhere");
        // Kept, and used as it stands: a stand-in for the offset comes back in the lift.
        g.eye = Vec3::new(at.x - 4.0, at.y, 46.0);
        let (key, bands, offset) = kept.expect("the offset was kept");
        assert_eq!(key, near);
        let mut stand_in = Some((key, bands, offset + 7.5));
        let with = g.still_shift_at(at, near, &mut stand_in);
        assert!(
            (with - g.shift_at(at)).abs() > 1.0,
            "the kept offset was used, not worked out"
        );
        // Another key (the offsets round it changed): worked out again.
        let mut stale = Some((near ^ 1, bands, offset + 7.5));
        let again = g.still_shift_at(at, near, &mut stale);
        assert_eq!(again.to_bits(), g.shift_at(at).to_bits());
        assert_eq!(stale, Some((near, bands, offset)));
        // New knobs change the key.
        let mut knobs = g.knobs.clone();
        knobs.set(Knob::WalkLowpass, g.knobs.get(Knob::WalkLowpass) + 0.5);
        g.set_knobs(knobs);
        assert_ne!(g.near_key(at), near);
    }

    /// **A body in the water is drawn where physics puts it, on the bed drawn there**: out in a
    /// lake, where physics sinks a body 0.9 m, the bed is drawn that far under the water's level
    /// and the body is not moved; in its shallows a body sunk less is drawn as deep, and scenery
    /// standing in the water is drawn where retail places it.
    #[test]
    fn a_body_in_the_water_is_drawn_where_physics_puts_it_on_the_bed_drawn_there() {
        let heights = vec![28.0f32; WORLD_SIDE * WORLD_SIDE];
        // A lake forty vertices across, fresh standing water, in grassland.
        let words: Vec<u16> = (0..WORLD_SIDE * WORLD_SIDE)
            .map(|k| {
                if (780..820).contains(&(k % WORLD_SIDE)) {
                    17 << 2
                } else {
                    1 << 2
                }
            })
            .collect();
        let water = drawn::shore::held(&drawn::shore::water_field(WORLD_SIDE, &heights, &words));
        let mut g = RemasterGround {
            world: Some(Arc::new(World::on_default_grid(heights, words, water))),
            active: true,
            viewer: (100, 100),
            ..RemasterGround::default()
        };
        let (x, y) = (800.0 * 24.0 + 5.0, 800.0 * 24.0 + 7.0);
        g.eye = Vec3::new(x, y - 10.0, 32.0);
        let deep = Vec3::new(x, y, 28.0 - 0.9);
        assert!(g.shift_at(deep).abs() < 1e-5, "{}", g.shift_at(deep));
        let bed = g.ground_at(x, y).expect("the world is read");
        assert!((bed - deep.z).abs() < 1e-4, "the bed under the body: {bed}");
        // In the cell on the lake's west edge, by its water corner: physics sinks a body 0.45 m.
        let (sx, sy) = (779.0 * 24.0 + 19.0, 800.0 * 24.0 + 7.0);
        let shallow = Vec3::new(sx, sy, 28.0 - 0.45);
        assert!(g.shift_at(shallow).abs() < 1e-5, "{}", g.shift_at(shallow));
        let bed = g.ground_at(sx, sy).expect("the world is read");
        assert!(
            (bed - shallow.z).abs() < 1e-4,
            "the bed in the shallows: {bed}"
        );
        assert_eq!(g.lifts(x, y, 28.0), [0.0; 2]);
        assert_eq!(g.lifts(sx, sy, 28.0), [0.0; 2]);
    }

    /// The root mean square and the worst of `v`'s second difference.
    fn second_difference(v: &[f32]) -> (f32, f32) {
        let d: Vec<f32> = v.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect();
        // LINT-OK: a few hundred frames.
        #[allow(clippy::cast_precision_loss)]
        let rms = (d.iter().map(|x| x * x).sum::<f32>() / d.len().max(1) as f32).sqrt();
        (rms, d.iter().fold(0.0f32, |m, x| m.max(x.abs())))
    }

    /// One frame of a body running under the orbit camera at `fps`: the height its feet are
    /// drawn at, on the ground, and the height of the eye the frame is drawn from; and how far
    /// the body is lifted.
    fn running_frame(
        c: &mut dereth_client_runtime::character::Character,
        g: &mut RemasterGround,
        t: &mut f64,
        fps: f64,
    ) -> (f32, f32, f32) {
        use dereth_client_runtime::camera::CameraInput;
        *t += 1.0 / fps;
        c.update(dereth_primitives::LocalTime(*t));
        c.update_camera(
            CameraInput::default(),
            dereth_primitives::LocalTime(*t),
            1.0 / fps,
        );
        let eye = c.camera_render_frame().expect("the eye is placed");
        g.eye = eye.origin;
        let lift = g.body_lift(c);
        (
            drawn_feet(c).z + lift,
            g.eye_over(eye, Some(c)).origin.z,
            lift,
        )
    }

    /// **A body running over uneven drawn ground under the orbit camera, and the eye following
    /// it, ride the ground every frame**: where retail's ground is level and the drawn ground
    /// rises most of a meter off it, a body running at 120 frames a second, drawn between its
    /// 30 Hz physics ticks, is lifted onto the ground where it is drawn, and the eye rises with
    /// it. The height of each moves on evenly frame to frame, rather than holding still between
    /// ticks and stepping at each one.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_running_body_and_the_eye_following_it_ride_the_drawn_ground_every_frame() {
        let store = Arc::new(dereth_dat::testing::open_store_or_fail());
        let region = dereth_world_data::landblock::load_region(&store).expect("the region");
        let block: u16 = 0x8A8C;
        let (bx, by) = (i32::from(block >> 8), i32::from(block & 0xFF));
        let mut c = dereth_client_runtime::character::Character::new(
            &store,
            &region,
            block,
            (122.75, 45.15),
        )
        .expect("a body");
        let _ = c.set_viewer_block((bx, by));
        // Facing north-west, over the rise.
        c.face_heading(316.0);
        c.camera.orbit_active = true;
        c.drawn_between_ticks = true;
        let table = dereth_terrain::land::mesh::height_table(&region);
        // LINT-OK: block coordinates, far inside f32's exact range.
        #[allow(clippy::cast_precision_loss)]
        let global = (bx as f32 * BLOCK_METERS, by as f32 * BLOCK_METERS);
        let mut g = RemasterGround {
            world: Some(Arc::new(read_world(
                &store,
                &table,
                region.land_defs.land_grid(),
            ))),
            active: true,
            viewer: (bx, by),
            global,
            // The offsets worked out on the frame's thread.
            worker_tried: true,
            ..RemasterGround::default()
        };
        for _ in 0..64 {
            g.keep_fields_from(Some(&store));
        }
        let fps = 120.0;
        let mut t = 10.0;
        for _ in 0..60 {
            running_frame(&mut c, &mut g, &mut t, fps);
        }
        c.input.forward = true;
        c.input.run = true;
        // Up to speed.
        for _ in 0..60 {
            running_frame(&mut c, &mut g, &mut t, fps);
        }
        let run: Vec<(f32, f32, f32)> = (0..240)
            .map(|_| running_frame(&mut c, &mut g, &mut t, fps))
            .collect();
        let (low, high) = run
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), f| (l.min(f.2), h.max(f.2)));
        assert!(
            high - low > 0.5,
            "the drawn ground leaves retail's along the way: lifted {low} to {high}"
        );
        for (what, heights) in [
            ("the feet", run.iter().map(|f| f.0).collect::<Vec<_>>()),
            ("the eye", run.iter().map(|f| f.1).collect::<Vec<_>>()),
        ] {
            let (rms, worst) = second_difference(&heights);
            assert!(
                rms < 0.002 && worst < 0.01,
                "{what}: the height's second difference frame to frame is {rms} m on average, \
                 {worst} m at worst"
            );
        }
    }
}
