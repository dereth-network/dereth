//! A landblock's objects baked off the frame.
//!
//! While the landscape streams over several frames (a connected client), the part of a block's
//! bake that needs no device is made on a thread of its own: the block's mesh, what stands on it
//! ([`land::place_objects`]) and every placement's triangles gathered by surface
//! ([`land::gather_objects`]), which together are most of a bake's time. A few threads bake at
//! once, each block on one of them, so the blocks round a portal's arrival are baked side by side
//! rather than one after another; how many, and on how many threads each makes its pictures, the
//! machine's size says, a share of it kept for the frame ([`pool_shape_for`]). The frame finishes
//! them:
//! the pictures and pipeline states the surfaces resolve to, the interior cells and the
//! buildings' openings ([`LandContext::finish_objects`]). Both sides run the same functions as a
//! bake on the frame does, so a block baked off the frame is the block baked on it; an offline run
//! or a capture bakes on the frame.
//!
//! The bake also decodes the pictures of the block's surfaces the frame has not resolved yet,
//! as texture resolution decodes them, with their compressed mip chains, and works out each
//! surface's bounding sphere: the frame resolves the surfaces from those. Bakes under way at once
//! share the pictures they decode ([`SharedPictures`]): neighboring blocks name many of the same.
//!
//! The bake makes the block's interior cells' meshes ready too, as far as they are without the
//! device ([`land::ReadyRooms`]): triangulated, their vertices written and lit by the world's room
//! light. The frame resolves their surfaces and takes them.
//!
//! With a body in the world, the bake also makes the block's interior cells ready for its
//! physics from the same decode ([`DatLandSource::prepare_decoded_cells`]), and the frame takes
//! them in when it finishes the block. A block the window builds without objects holds no rooms,
//! so its cells are not read at all.
//!
//! A bake is made for what it was asked under ([`BakeKey`]): the block's detail, the land's
//! inputs and the switches. One that comes back for anything else is thrown away and asked for
//! again.

use std::sync::{mpsc, Condvar, Mutex, PoisonError};

use dereth_primitives::LandblockId;
use dereth_world_data::land_source::{DatLandSource, PreparedCells};

use super::land::{self, ObjectKnobs, PreparedObjects, ReadyRoom, ReadyRooms};
use super::*;

/// What every bake off the frame is made from: the files, the land's region and ground, and the
/// switches. Made again whenever any of them changes.
pub(super) struct BakeFrom {
    /// [`LandContext`]'s `bake_epoch` it was made for.
    pub(super) epoch: u64,
    pub(super) store: Arc<RetailDatStore>,
    pub(super) region: Arc<dereth_assets::Region>,
    /// The region whose land surface draws the ground, when it is not [`Self::region`]'s.
    pub(super) ground: Option<Arc<dereth_assets::Region>>,
    /// The terrain types the ground has a picture for.
    pub(super) drawn: u32,
    pub(super) table: Box<[f32; dereth_terrain::consts::LAND_HEIGHT_TABLE_LEN]>,
    pub(super) knobs: ObjectKnobs,
    /// The texture detail and image scale the surfaces' pictures are decoded at, and whether
    /// the files held their high-resolution pictures.
    pub(super) pictures: (u32, dereth_render::texture::ImageScale, bool),
    /// The world's room light, which lights the interior cells' meshes.
    pub(super) room_light: Option<Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
    /// What the fixed objects' models wear ([`BakeCache::dressed`]).
    pub(super) dressed: Arc<DressedModels>,
}

/// What a bake off the frame was made for: compared with what the frame would bake the block for
/// now before it is taken.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct BakeKey {
    pub(super) spec: SlotSpec,
    /// The land's inputs' generation ([`LandContext`]'s `bake_epoch`).
    pub(super) epoch: u64,
    pub(super) knobs: ObjectKnobs,
}

/// One block asked for.
pub(super) struct BakeJob {
    pub(super) key: BakeKey,
    pub(super) from: Arc<BakeFrom>,
    /// The pictures the frame has resolved already, which are not decoded again.
    pub(super) known: Arc<HashSet<PictureKey>>,
    /// The body's land, whose physics takes the block's interior cells; `None` with no body.
    pub(super) land: Option<Arc<DatLandSource>>,
}

/// One block baked off the frame, as far as it is without the device.
pub(super) struct BakeDone {
    pub(super) key: BakeKey,
    pub(super) lb: CellLandblock,
    /// The record as the ground's land surface draws it, where a terrain type it has no picture
    /// for was filled.
    pub(super) filled: Option<CellLandblock>,
    /// The mesh, before its vertex lighting: the frame lights it with the light it has then.
    pub(super) mesh: LandblockMesh,
    pub(super) objects: PreparedObjects,
    /// The block's interior cells made ready for the body's physics, from the decode its objects
    /// were made from; `None` with no body.
    pub(super) physics_cells: Option<PreparedCells>,
}

/// A job for a [`Pool`]: the block it is for. The waiting job nearest the viewer's block is
/// started first.
trait ForBlock: Send + 'static {
    fn block(&self) -> (i32, i32);
}

impl ForBlock for BakeJob {
    fn block(&self) -> (i32, i32) {
        (self.key.spec.block_x, self.key.spec.block_y)
    }
}

/// What a pool's threads share with the frame: the jobs asked for and not started, and the
/// viewer's block, the nearest to which is started first.
struct Queue<J> {
    jobs: Vec<J>,
    viewer: (i32, i32),
    stop: bool,
}

/// Threads that take jobs from one queue, the waiting job nearest the viewer first, each making
/// what a job makes through a state of its own, and hand back what they made as they finish.
struct Pool<J, R> {
    shared: Arc<(Mutex<Queue<J>>, Condvar)>,
    done: mpsc::Receiver<R>,
    threads: usize,
}

impl<J: ForBlock, R: Send + 'static> Pool<J, R> {
    /// Start up to `threads` threads named `name`, each making its state with `state` and each
    /// job's result with `work`. As many as start make the pool; `None` where not one does (a
    /// build with no threads).
    fn start<S: 'static>(
        name: &str,
        threads: usize,
        state: impl Fn() -> S + Send + Clone + 'static,
        work: fn(J, &mut S) -> R,
    ) -> Option<Self> {
        Self::start_at(name, threads, false, state, work)
    }

    /// [`Self::start`], the threads below the frame's priority when `background`
    /// ([`crate::workers::lower_background_with`]).
    fn start_at<S: 'static>(
        name: &str,
        threads: usize,
        background: bool,
        state: impl Fn() -> S + Send + Clone + 'static,
        work: fn(J, &mut S) -> R,
    ) -> Option<Self> {
        let shared = Arc::new((
            Mutex::new(Queue {
                jobs: Vec::new(),
                viewer: (0, 0),
                stop: false,
            }),
            Condvar::new(),
        ));
        let (send, done) = mpsc::channel();
        let mut started = 0;
        for _ in 0..threads.max(1) {
            let (queue, send, state) = (Arc::clone(&shared), send.clone(), state.clone());
            let spawned = crate::workers::spawn(name, move || {
                if background {
                    crate::workers::lower_this_background_thread();
                }
                run(&queue, &send, state, work);
            });
            if spawned.is_err() {
                break;
            }
            started += 1;
        }
        (started > 0).then_some(Self {
            shared,
            done,
            threads: started,
        })
    }

    /// Make `job` too, in place of any job for its block still waiting, with the viewer in block
    /// `viewer`.
    fn ask(&self, job: J, viewer: (i32, i32)) {
        let (lock, wake) = &*self.shared;
        let mut q = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let block = job.block();
        q.jobs.retain(|j| j.block() != block);
        q.jobs.push(job);
        q.viewer = viewer;
        wake.notify_one();
    }

    /// Drop the jobs still waiting that `keep` does not keep, with the viewer in block `viewer`.
    fn keep(&self, viewer: (i32, i32), keep: impl Fn((i32, i32)) -> bool) {
        let mut q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        q.viewer = viewer;
        q.jobs.retain(|j| keep(j.block()));
    }
}

impl<J, R> Drop for Pool<J, R> {
    fn drop(&mut self) {
        let (lock, wake) = &*self.shared;
        lock.lock().unwrap_or_else(PoisonError::into_inner).stop = true;
        wake.notify_all();
    }
}

/// One of a pool's threads: the waiting job nearest the viewer, made, until told to stop or the
/// frame's side is gone. Its state is its own, kept for its life.
fn run<J: ForBlock, R, S>(
    shared: &(Mutex<Queue<J>>, Condvar),
    send: &mpsc::Sender<R>,
    state: impl FnOnce() -> S,
    work: fn(J, &mut S) -> R,
) {
    let mut state = state();
    loop {
        let job = {
            let (lock, wake) = shared;
            let mut q = lock.lock().unwrap_or_else(PoisonError::into_inner);
            while q.jobs.is_empty() && !q.stop {
                q = wake.wait(q).unwrap_or_else(PoisonError::into_inner);
            }
            if q.stop {
                return;
            }
            let viewer = q.viewer;
            let apart = |j: &J| {
                let (x, y) = j.block();
                let (dx, dy) = (x - viewer.0, y - viewer.1);
                (dx.abs().max(dy.abs()), dx * dx + dy * dy)
            };
            let nearest = (0..q.jobs.len())
                .min_by_key(|&i| (apart(&q.jobs[i]), i))
                .unwrap_or(0);
            q.jobs.swap_remove(nearest)
        };
        if send.send(work(job, &mut state)).is_err() {
            return;
        }
    }
}

/// How many threads one picture's mip chain may spread a level's encode across, its own thread
/// included: the most the picture codecs take for one level.
const PICTURE_SPREAD: usize = 4;

/// How many of a machine's `cores` hardware threads the bakes leave alone: a quarter, and at
/// least two. They are the frame's own thread, the device's, and the scene's other workers' (the
/// mip chains, the ground's pictures, the interior cells).
fn reserved_for(cores: usize) -> usize {
    cores.div_ceil(4).max(2)
}

/// How many of the bakes' pictures are made at once on a machine of `cores` hardware threads,
/// all the bakes together: as many as fill what the bakes may use, the threads [`reserved_for`]
/// the frame kept back, each picture taken to spread over [`PICTURE_SPREAD`] threads. At least
/// one.
fn pictures_at_once(cores: usize) -> usize {
    (cores.saturating_sub(reserved_for(cores)) / PICTURE_SPREAD).max(1)
}

/// How many blocks are baked at once off the frame on a machine of `cores` hardware threads, and
/// on how many threads each makes its pictures: [`pictures_at_once`] shared out, a bake for
/// every two of them and at most four, so that a portal's arrival bakes the blocks round it side
/// by side where the machine has room and a dungeon block's many pictures still go a few at a
/// time. A small machine bakes one block at a time, a picture at a time.
fn pool_shape_for(cores: usize) -> (usize, usize) {
    let pictures = pictures_at_once(cores);
    let bakes = (pictures / 2).clamp(1, 4);
    (bakes, picture_threads_for(cores, bakes))
}

/// How many threads each of `bakes` bakes makes its pictures on, on a machine of `cores` hardware
/// threads: its share of [`pictures_at_once`], at least one.
fn picture_threads_for(cores: usize, bakes: usize) -> usize {
    (pictures_at_once(cores) / bakes.max(1)).max(1)
}

/// This machine's hardware threads; one where it cannot say (a build with no threads).
fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

/// The most pictures [`SharedPictures`] keeps: past it they are forgotten, and decoded again where
/// another bake wants one.
const SHARED_PICTURES: usize = 256;

/// The pictures decoded by the bakes under way, by surface, for the threads to share: blocks side
/// by side name many of the same pictures, and each is decoded once for all of them. A picture is
/// the same whichever bake decodes it. Forgotten when the last bake under way finishes, when the
/// bakes are made from anything else (`F`, a [`BakeFrom`]), and past [`SHARED_PICTURES`].
struct SharedPictures<F, P>(Mutex<Shared<F, P>>);

/// What [`SharedPictures`] holds.
struct Shared<F, P> {
    /// What the pictures were decoded from.
    from: Option<Arc<F>>,
    /// How many bakes are under way.
    bakes: usize,
    /// Each picture, or the one decoding it: `None` for a surface with no picture.
    pictures: HashMap<PictureKey, Arc<std::sync::OnceLock<Option<Arc<P>>>>>,
}

impl<F, P> Default for SharedPictures<F, P> {
    fn default() -> Self {
        Self(Mutex::new(Shared {
            from: None,
            bakes: 0,
            pictures: HashMap::new(),
        }))
    }
}

impl<F, P> SharedPictures<F, P> {
    /// A bake from `from` under way, until what this returns is dropped.
    fn enter(&self, from: &Arc<F>) -> Underway<'_, F, P> {
        let mut s = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !s.from.as_ref().is_some_and(|f| Arc::ptr_eq(f, from)) {
            s.from = Some(Arc::clone(from));
            s.pictures.clear();
        }
        s.bakes += 1;
        Underway(self)
    }

    /// Picture `key` from `from`: the one another bake under way has decoded or is decoding,
    /// waited for, or `decode`d here.
    fn picture(
        &self,
        from: &Arc<F>,
        key: &PictureKey,
        decode: impl FnOnce() -> Option<P>,
    ) -> Option<Arc<P>> {
        let cell = {
            let mut s = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if !s.from.as_ref().is_some_and(|f| Arc::ptr_eq(f, from)) {
                drop(s);
                return decode().map(Arc::new);
            }
            if s.pictures.len() >= SHARED_PICTURES && !s.pictures.contains_key(key) {
                s.pictures.clear();
            }
            Arc::clone(s.pictures.entry(key.clone()).or_default())
        };
        cell.get_or_init(|| decode().map(Arc::new)).clone()
    }
}

/// A bake under way ([`SharedPictures::enter`]); the last to finish forgets the pictures.
struct Underway<'a, F, P>(&'a SharedPictures<F, P>);

impl<F, P> Drop for Underway<'_, F, P> {
    fn drop(&mut self) {
        let mut s = self.0 .0.lock().unwrap_or_else(PoisonError::into_inner);
        s.bakes = s.bakes.saturating_sub(1);
        if s.bakes == 0 {
            s.from = None;
            s.pictures.clear();
        }
    }
}

/// The threads that bake blocks' objects off the frame, each block on one of them, each thread
/// with a decode memo of its own and the pictures shared ([`SharedPictures`]).
pub(super) struct BakeWorker(Pool<BakeJob, (SlotSpec, Option<BakeDone>)>);

impl std::fmt::Debug for BakeWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BakeWorker")
            .field("threads", &self.0.threads)
            .finish_non_exhaustive()
    }
}

impl BakeWorker {
    /// Start as many threads as [`pool_shape_for`] this machine says, or `threads` when given,
    /// each making its pictures on its share of the machine ([`picture_threads_for`]); `None`
    /// where not one can be started, and blocks are baked on the frame.
    pub(super) fn start(threads: Option<usize>) -> Option<Self> {
        let pictures: Arc<SharedPictures<BakeFrom, PrefetchedTexture>> = Arc::default();
        let cores = cores();
        let bakes = threads.unwrap_or_else(|| pool_shape_for(cores).0);
        let picture_threads = picture_threads_for(cores, bakes);
        Pool::start_at(
            "landblock bakes",
            bakes,
            true,
            move || (BakeCache::default(), Arc::clone(&pictures), picture_threads),
            |job: BakeJob, (cache, pictures, picture_threads)| {
                (job.key.spec, bake(job, cache, pictures, *picture_threads))
            },
        )
        .map(Self)
    }

    /// How many threads bake.
    pub(super) fn threads(&self) -> usize {
        self.0.threads
    }

    /// Bake `job`'s block too, in place of any job for it still waiting, with the viewer in block
    /// `viewer`.
    pub(super) fn ask(&self, job: BakeJob, viewer: (i32, i32)) {
        self.0.ask(job, viewer);
    }

    /// Drop the jobs still waiting that `keep` does not keep, with the viewer in block `viewer`.
    pub(super) fn keep(&self, viewer: (i32, i32), keep: impl Fn((i32, i32)) -> bool) {
        self.0.keep(viewer, keep);
    }

    /// A block a thread is done with: its spec, and the bake, or `None` for a block whose
    /// record the files do not hold.
    pub(super) fn try_take(&self) -> Option<(SlotSpec, Option<BakeDone>)> {
        self.0.done.try_recv().ok()
    }
}

/// A teleport's own block whose interior cells are read, and their meshes made ready, off the
/// frame while the tunnel comes up ([`RoomsWorker`]).
struct RoomsJob {
    block: (i32, i32),
    from: Arc<BakeFrom>,
}

impl ForBlock for RoomsJob {
    fn block(&self) -> (i32, i32) {
        self.block
    }
}

/// A teleport's own block's interior cells read and their meshes made ready: the block, what they
/// were made from, the cells and the meshes.
pub(super) type RoomsMade = (
    (i32, i32),
    Arc<BakeFrom>,
    Vec<dereth_world_data::env_cells::DecodedCell>,
    ReadyRooms,
);

/// The thread that reads a teleport's own block's interior cells and makes their meshes ready
/// ([`ReadyRooms`]) as the teleport lands, so that the block's bake on the frame, once the tunnel
/// is up, takes them rather than making them itself: a dungeon's rooms are most of that bake. The
/// same for the viewer's block baked again on the frame once the mip chains of the pictures it
/// first drew provisionally are done.
pub(super) struct RoomsWorker(Pool<RoomsJob, RoomsMade>);

impl std::fmt::Debug for RoomsWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RoomsWorker").finish_non_exhaustive()
    }
}

impl RoomsWorker {
    /// Start the thread; `None` where it cannot be started, and the block makes its rooms itself.
    pub(super) fn start() -> Option<Self> {
        Pool::start(
            "arrival rooms",
            1,
            BakeCache::default,
            |job: RoomsJob, cache| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // LINT-OK: a block the window holds, both halves within 0..=0xFE. Not a float.
                let block = ((job.block.0 as u16) << 8) | (job.block.1 as u16);
                let cells = dereth_world_data::env_cells::EnvCellLoader::new()
                    .load_block(&job.from.store, block);
                cache.dressed = Arc::clone(&job.from.dressed);
                let rooms = ReadyRooms::of(
                    &cells,
                    job.from.room_light.clone(),
                    Some((&job.from.store, cache, job.from.knobs)),
                );
                (job.block, job.from, cells, rooms)
            },
        )
        .map(Self)
    }
}

/// Rooms the player may step into next, read and their meshes made ready off the frame
/// ([`RoomsAheadWorker`]).
struct RoomsAheadJob {
    block: (i32, i32),
    rooms: Vec<CellId>,
    from: Arc<BakeFrom>,
    asked: u64,
    /// The pictures the frame holds already, which are not made again.
    known: Arc<HashSet<PictureKey>>,
}

impl ForBlock for RoomsAheadJob {
    fn block(&self) -> (i32, i32) {
        self.block
    }
}

/// Rooms made ahead: which ask they answer, what they were made from, and each room read, its
/// geometry for the body's physics, and its mesh made ready.
pub(super) type RoomsAheadMade = (
    u64,
    Arc<BakeFrom>,
    Vec<(PictureKey, PrefetchedTexture)>,
    Vec<(
        dereth_world_data::env_cells::DecodedCell,
        Arc<dereth_physics::source::EnvCellGeometry>,
        ReadyRoom,
    )>,
    Option<Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
    Option<ObjectKnobs>,
);

/// The thread that reads the rooms the player may step into next and makes their meshes ready,
/// so the step that takes them in puts them in rather than making them on its frame: the same
/// work, done before it is needed.
pub(super) struct RoomsAheadWorker(Pool<RoomsAheadJob, RoomsAheadMade>);

impl std::fmt::Debug for RoomsAheadWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RoomsAheadWorker").finish_non_exhaustive()
    }
}

impl RoomsAheadWorker {
    /// Start the thread; `None` where it cannot be started, and the rooms are made when taken in.
    pub(super) fn start() -> Option<Self> {
        Pool::start_at(
            "rooms ahead",
            1,
            true,
            BakeCache::default,
            |job: RoomsAheadJob, cache| {
                let mut loader = dereth_world_data::env_cells::EnvCellLoader::new();
                let cells: Vec<dereth_world_data::env_cells::DecodedCell> = job
                    .rooms
                    .iter()
                    .filter_map(|c| loader.load_cell(&job.from.store, *c))
                    .collect();
                cache.dressed = Arc::clone(&job.from.dressed);
                let ready = ReadyRooms::of(
                    &cells,
                    job.from.room_light.clone(),
                    Some((&job.from.store, cache, job.from.knobs)),
                );
                // Their pictures too, but those the frame holds already.
                let pictures: Vec<(PictureKey, PrefetchedTexture)> =
                    wanted(room_pictures(&job.from, cache, &cells), &job.known)
                        .into_iter()
                        .filter_map(|k| prefetch(&job.from, &k).map(|t| (k, t)))
                        .collect();
                let (light, knobs, rooms) = ready.into_rooms();
                let made = cells
                    .into_iter()
                    .zip(rooms)
                    .map(|(d, r)| {
                        let g = Arc::new(dereth_world_data::env_cells::physics_geometry(&d));
                        (d, g, r)
                    })
                    .collect();
                (job.asked, job.from, pictures, made, light, knobs)
            },
        )
        .map(Self)
    }

    /// Ask for `rooms` of `block`, from `from`, in place of anything asked for that block before.
    pub(super) fn ask(
        &self,
        block: (i32, i32),
        rooms: Vec<CellId>,
        from: Arc<BakeFrom>,
        asked: u64,
        known: Arc<HashSet<PictureKey>>,
    ) {
        self.0.ask(
            RoomsAheadJob {
                block,
                rooms,
                from,
                asked,
                known,
            },
            block,
        );
    }

    /// What it has made since asked.
    pub(super) fn take(&self) -> Vec<RoomsAheadMade> {
        self.0.done.try_iter().collect()
    }

    /// What it has made, waiting for the next to be done. `None` where the thread has gone.
    pub(super) fn wait(&self) -> Option<RoomsAheadMade> {
        self.0.done.recv().ok()
    }
}

/// The thread that lets go of what the frame is done with, so that freeing it takes no share of
/// the frame: a dungeon block's decoded cells are many small pieces, and freeing them on the frame
/// takes tens of milliseconds. What it is given is dropped there as it comes, in order.
pub(super) struct Discards(mpsc::Sender<Box<dyn Send>>);

impl std::fmt::Debug for Discards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Discards").finish_non_exhaustive()
    }
}

impl Discards {
    /// Start the thread; `None` where it cannot be started, and what the frame is done with is
    /// dropped on the frame.
    pub(super) fn start() -> Option<Self> {
        let (send, take) = mpsc::channel::<Box<dyn Send>>();
        crate::workers::spawn("discards", move || {
            for discarded in take {
                drop(discarded);
            }
        })
        .ok()?;
        Some(Self(send))
    }

    /// Let go of `what` on the thread; here, where the thread has gone.
    pub(super) fn discard(&self, what: Box<dyn Send>) {
        if let Err(mpsc::SendError(what)) = self.0.send(what) {
            drop(what);
        }
    }

    /// [`Self::discard`] for a land source to call ([`DatLandSource::let_go_with`]).
    pub(super) fn hook(&self) -> dereth_world_data::land_source::LetGo {
        let send = self.0.clone();
        Box::new(move |what| {
            if let Err(mpsc::SendError(what)) = send.send(what) {
                drop(what);
            }
        })
    }
}

/// `job`'s block baked as far as it is without the device, through `cache`, its pictures shared
/// with the other bakes under way through `pictures` and made `picture_threads` at a time; `None`
/// for a block whose record the files do not hold.
fn bake(
    job: BakeJob,
    cache: &mut BakeCache,
    pictures: &SharedPictures<BakeFrom, PrefetchedTexture>,
    picture_threads: usize,
) -> Option<BakeDone> {
    let _underway = pictures.enter(&job.from);
    let from = &*job.from;
    cache.dressed = Arc::clone(&from.dressed);
    let spec = job.key.spec;
    let (bx, by) = (spec.block_x, spec.block_y);
    let lb = read_landblock_on(&from.store, &from.region.land_defs.land_grid(), bx, by)?;
    let (mesh, filled) = land::landblock_mesh(
        &lb,
        from.drawn,
        from.ground.as_deref().unwrap_or(&from.region),
        &from.table,
        spec,
    );
    let scenery_shift: Option<&dyn Fn(f32, f32, f32) -> f32> = None;
    let placed = land::place_objects(
        &from.store,
        &from.region,
        (&lb, &mesh, bx, by),
        from.knobs,
        &|_, _| false,
        scenery_shift,
    );
    let mut gathered = land::gather_objects(&from.store, cache, None, &placed, from.knobs);
    let mut drawn = Vec::new();
    for (_, assembly) in &mut gathered.sides {
        assembly.work_out_spheres();
        drawn.extend(assembly.pictures());
    }
    // The pictures of the block's indoor cells too: a dungeon's walls are most of its pictures.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let block = ((bx as u16) << 8) | (by as u16);
    let mut cell_loader = dereth_world_data::env_cells::EnvCellLoader::new();
    let cells = cell_loader.load_block(&from.store, block);
    // The same cells for the body's physics, which the frame would otherwise decode again: none
    // where the body's land holds them already.
    let physics_cells = job
        .land
        .as_ref()
        .filter(|land| {
            !dereth_physics::LandSource::landblock_resident(land.as_ref(), LandblockId(block))
        })
        .map(|land| land.prepare_decoded_cells(LandblockId(block), &cells, cell_loader.stats));
    drawn.extend(room_pictures(from, cache, &cells));
    let wanted = wanted(drawn, &job.known);
    // The rooms are made ready on a thread of their own while the pictures are made.
    let (textures, rooms) = std::thread::scope(|scope| {
        let rooms = scope.spawn(|| {
            crate::workers::lower_this_background_thread();
            ReadyRooms::of(
                &cells,
                from.room_light.clone(),
                Some((&from.store, &mut *cache, from.knobs)),
            )
        });
        let textures: Vec<_> = in_parallel(&wanted, picture_threads, |k| {
            pictures
                .picture(&job.from, k, || prefetch(from, k))
                .map(|t| (k.clone(), t))
        })
        .into_iter()
        .flatten()
        .collect();
        let rooms = rooms
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        (textures, rooms)
    });
    Some(BakeDone {
        key: job.key,
        lb,
        filled,
        mesh,
        objects: PreparedObjects {
            placed,
            gathered,
            objects_visual: false,
            textures,
            cells: Some(cells),
            rooms: Some(rooms),
        },
        physics_cells,
    })
}

/// `drawn`, each picture once and in the order of their surfaces, but those in `known`.
fn wanted(mut drawn: Vec<PictureKey>, known: &HashSet<PictureKey>) -> Vec<PictureKey> {
    drawn.sort_by_key(|k| k.surface.0);
    // ORDER-OK: looked up only.
    let mut seen: HashSet<PictureKey> = HashSet::new();
    drawn.retain(|k| !known.contains(k) && seen.insert(k.clone()));
    drawn
}

/// The pictures `cells` draw with: their own surfaces' and those of the parts of what stands in
/// them, under what they wear.
fn room_pictures(
    from: &BakeFrom,
    cache: &mut BakeCache,
    cells: &[dereth_world_data::env_cells::DecodedCell],
) -> Vec<PictureKey> {
    let store = &*from.store;
    let mut surfaces: Vec<DataId> = Vec::new();
    let mut models: HashSet<DataId> = HashSet::new();
    for d in cells {
        surfaces.extend(d.cell.surfaces.iter().copied());
        models.extend(d.cell.static_objects.iter().map(|o| o.id));
    }
    // And of what stands in them: each setup's parts, or the graphics object itself.
    let mut parts: HashSet<DataId> = HashSet::new();
    let mut worn = Vec::new();
    for m in models {
        let of_model = match dereth_dat::divine_type(m) {
            Some(DbType::Setup) => store
                .read_typed(DbType::Setup, m)
                .ok()
                .and_then(|b| dereth_assets::Setup::decode_payload_in(store.era_of(m), m, &b).ok())
                .map_or_else(Vec::new, |s| s.parts),
            Some(DbType::GfxObj) => vec![m],
            _ => Vec::new(),
        };
        let wears = from.dressed.get(&m);
        for (i, part) in of_model.into_iter().enumerate() {
            match wears.and_then(|w| w.get(i)?.as_ref()) {
                Some(w) => worn.push((part, w)),
                None => {
                    parts.insert(part);
                }
            }
        }
    }
    let surfaces_of = |p: DataId| {
        store
            .read_typed(DbType::GfxObj, p)
            .ok()
            .and_then(|b| dereth_assets::GfxObj::decode_payload_in(store.era_of(p), p, &b).ok())
            .map_or_else(Vec::new, |o| o.surfaces)
    };
    for p in parts {
        surfaces.extend(surfaces_of(p));
    }
    let mut pictures: Vec<PictureKey> = surfaces.into_iter().map(PictureKey::from).collect();
    let textures = TextureStore::with_environment_texture_detail(store, from.pictures.0);
    for (p, wears) in worn {
        pictures.extend(surfaces_of(p).into_iter().map(|surface| PictureKey {
            surface,
            appearance: cache.appearance_for(store, &textures, Some(surface), Some(wears)),
        }));
    }
    pictures
}

/// `f` of each of `items`, in their order, made on up to `threads` background threads at once, each taking
/// every `threads`-th item.
fn in_parallel<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let threads = threads.clamp(1, items.len().max(1));
    if threads == 1 {
        return items.iter().map(f).collect();
    }
    let mut made: Vec<Option<R>> = items.iter().map(|_| None).collect();
    std::thread::scope(|scope| {
        let f = &f;
        let runs: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    crate::workers::lower_this_background_thread();
                    items
                        .iter()
                        .enumerate()
                        .skip(t)
                        .step_by(threads)
                        .map(|(k, item)| (k, f(item)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for run in runs {
            let done = run
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            for (k, r) in done {
                made[k] = Some(r);
            }
        }
    });
    made.into_iter().flatten().collect()
}

/// Picture `key`, decoded as texture resolution decodes it: scaled to the image scale, and a
/// compressed picture's mip chain built. `None` where the surface has no picture, or it does not
/// decode: the frame then does as it would.
fn prefetch(from: &BakeFrom, key: &PictureKey) -> Option<PrefetchedTexture> {
    let (detail, scale, _) = from.pictures;
    let textures = TextureStore::with_environment_texture_detail(&from.store, detail);
    let clip_map = read_surface(&from.store, key.surface)?.surface_type
        & dereth_render::surface::surface_type::BASE1_CLIPMAP
        != 0;
    let texture = key.appearance.texture.unwrap_or(key.surface);
    let shift = key
        .appearance
        .palette
        .as_ref()
        .and_then(|p| p.build(&textures))
        .map(|(palette, _)| palette);
    let data = textures
        .texture_data_shifted(texture, clip_map, shift.as_ref())
        .ok()?;
    let scaled = dereth_render::texture::scale_surface(&data, scale).ok()?;
    let (key, _) = combined_key(&textures, Some(texture), shift.as_ref());
    let chain = if crate::mip_worker::MipWorker::needs_chain(&scaled) && !key.is_uncached() {
        dereth_render::mip::compressed_system_chain(&scaled)
            .ok()
            .flatten()
            // LINT-OK: the image scale's shift count, as texture resolution casts it.
            .map(|c| ((key.raw(), scale as u32), Arc::new(c)))
    } else {
        None
    };
    Some(PrefetchedTexture {
        source: (data.width, data.height),
        data: scaled,
        chain,
        made_at: (detail, scale),
    })
}

/// Whether `a` and `b` are the same room light, or both none.
fn same_room_light(
    a: Option<&Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
    b: Option<&Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

/// What a block's build does with its objects.
pub(super) enum OffFrame {
    /// Baked off the frame: the build finishes them.
    Ready(Box<BakeDone>),
    /// Asked of the threads and not done: the block waits.
    Wait,
    /// Baked on the frame, by the build.
    OnFrame,
}

impl SceneDraw {
    /// The switches the blocks' objects are baked with now.
    pub(super) fn object_knobs(&self, gpu: &Gpu) -> ObjectKnobs {
        let _ = gpu;
        ObjectKnobs {
            part_degrades: self.cfg.part_degrades,
            degrade_levels: self.cfg.degrade_levels,
            static_billboards: self.cfg.static_billboards,
            lod_object_guard: self.cfg.lod_object_guard,
        }
    }

    /// Take the blocks the threads are done with, and forget, there and here, the blocks no longer
    /// queued.
    pub(super) fn take_bakes(&mut self, ws: &WorldState) {
        let Some(worker) = self.land.bakes.as_ref() else {
            return;
        };
        while let Some((spec, done)) = worker.try_take() {
            let block = (spec.block_x, spec.block_y);
            let asked = self.land.bakes_asked.get(&block);
            match done {
                Some(done) if asked == Some(&done.key) => {
                    self.land.bakes_done.insert(block, done);
                }
                None if asked.is_some_and(|k| k.spec == spec) => {
                    self.land.bakes_asked.remove(&block);
                    self.land.bakes_on_frame.insert(block);
                }
                // Asked again for something else since.
                _ => {}
            }
        }
        let pending = &self.pending;
        self.land.bakes_asked.retain(|b, _| pending.contains_key(b));
        self.land.bakes_done.retain(|b, _| pending.contains_key(b));
        self.land.bakes_on_frame.retain(|b| pending.contains_key(b));
        let viewer = ws.streamer.window.viewer_block().unwrap_or((0, 0));
        worker.keep(viewer, |b| pending.contains_key(&b));
    }

    /// Take what the rooms thread has made for the teleport's own block, `block`: `Some(true)`
    /// when it is there for the bake to take, made from what the block would be baked from now
    /// (`from`); `Some(false)` while it is being made; `None` when it was not asked for, or was
    /// made from anything else, and the bake makes the rooms itself.
    fn arrival_rooms(&mut self, block: (i32, i32), from: &Arc<BakeFrom>) -> Option<bool> {
        if self.land.rooms_asked != Some(block) {
            return None;
        }
        if let Some(worker) = self.land.rooms.as_ref() {
            while let Ok(made) = worker.0.done.try_recv() {
                if made.0 == block {
                    self.land.rooms_made = Some(made);
                }
            }
        }
        let Some(made) = self.land.rooms_made.take() else {
            return self.land.rooms.as_ref().map(|_| false);
        };
        self.land.rooms_asked = None;
        if !Arc::ptr_eq(&made.1, from) {
            return None;
        }
        self.land.arrival_rooms = Some(made);
        self.land.rooms_taken += 1;
        Some(true)
    }

    /// Ask the rooms thread to read a teleport's own block `block`'s cells and make their meshes
    /// ready, from `from`, unless it has been asked already. Only while the landscape streams,
    /// with no other era's look (which bakes the block on the frame from its own files).
    pub(super) fn ask_arrival_rooms(&mut self, block: (i32, i32), from: Arc<BakeFrom>) {
        if self.land.rooms_asked == Some(block)
            || self.land.rooms_failed
            || !self.land.rooms_wanted
            || self.cfg.stream_budget.is_none()
            || self.land.objects.is_some()
        {
            return;
        }
        if self.land.rooms.is_none() {
            self.land.rooms = RoomsWorker::start();
            self.land.rooms_failed = self.land.rooms.is_none();
        }
        if let Some(worker) = self.land.rooms.as_ref() {
            worker.0.ask(RoomsJob { block, from }, block);
            self.land.rooms_asked = Some(block);
            self.land.rooms_made = None;
        }
    }

    /// What bakes off the frame are made from now, where that is known without the files: the
    /// last made, if nothing it was made for has changed since. `None` otherwise.
    pub(super) fn current_bake_from(&self) -> Option<Arc<BakeFrom>> {
        let land = &self.land;
        let knobs = ObjectKnobs {
            part_degrades: self.cfg.part_degrades,
            degrade_levels: self.cfg.degrade_levels,
            static_billboards: self.cfg.static_billboards,
            lod_object_guard: self.cfg.lod_object_guard,
        };
        land.bake_from
            .as_ref()
            .filter(|f| {
                f.epoch == land.bake_epoch
                    && f.knobs == knobs
                    && (f.pictures.0, f.pictures.1)
                        == (land.bake.environment_texture_detail, land.bake.image_scale)
                    && same_room_light(f.room_light.as_ref(), land.bake.room_light.as_ref())
            })
            .cloned()
    }

    /// Make a teleport's own block's rooms off the frame from here on, or not: on at first. Off,
    /// the block makes them itself when it is baked.
    pub fn make_arrival_rooms_off_frame(&mut self, on: bool) {
        self.land.rooms_wanted = on;
    }

    /// How many teleports' own blocks took their rooms made off the frame.
    #[must_use]
    pub fn arrival_rooms_taken(&self) -> u64 {
        self.land.rooms_taken
    }

    /// What block `block`'s build, `work`, does with its objects. While the landscape streams
    /// over several frames, a build that bakes the block's objects with the world's own look
    /// takes them baked off the frame: ready when the threads have them for what the block would be
    /// baked for now, and asked for otherwise while the block waits. Anything else bakes on the
    /// frame, the viewer's own block among it while the world is drawn: a window built round the
    /// viewer stands the camera and the body on that block at once. While the world is hidden (the
    /// portal tunnel, which holds while a block near the viewer waits), the viewer's own block
    /// bakes off the frame too, and the tunnel keeps moving.
    ///
    /// A teleport's own block is the exception. On the frame the teleport lands the world is hidden
    /// with nothing in its place yet, and the block waits, neither baked nor asked for; once the
    /// tunnel has been on the screen it is baked on the frame, as while the world is drawn, before
    /// anything else at the destination is built or asked for ([`Self::stream`]). Baked off the
    /// frame it would come seconds later where its pictures are many (a dungeon's), and the frame
    /// would still finish it, so the tunnel would only hold the longer.
    pub(super) fn bake_off_frame(
        &mut self,
        ws: &WorldState,
        store: &RetailDatStore,
        gpu: &Gpu,
        block: (i32, i32),
        work: SlotWork,
    ) -> OffFrame {
        let viewers =
            !self.cfg.viewer_block_off_frame && ws.streamer.window.viewer_block() == Some(block);
        if viewers
            && self.arriving
            && self.world_hidden
            && !self.tunnel_shown
            && self.cfg.stream_budget.is_some()
        {
            // Its rooms are made meanwhile, off the frame, if they were not asked for as it landed.
            if self.land.rooms_asked != Some(block) {
                let from = self.bake_from(store, self.object_knobs(gpu));
                self.ask_arrival_rooms(block, from);
            }
            return OffFrame::Wait;
        }
        // Baked on the frame, it takes its rooms if they were made; behind the tunnel it waits
        // for them while they are being made.
        if viewers && (!self.world_hidden || self.tunnel_shown) && self.cfg.stream_budget.is_some()
        {
            let from = self.bake_from(store, self.object_knobs(gpu));
            if self.arrival_rooms(block, &from) == Some(false) && self.world_hidden {
                return OffFrame::Wait;
            }
        }
        if self.cfg.stream_budget.is_none()
            || self.land.objects.is_some()
            || self.land.bakes_failed
            || self.land.bakes_on_frame.remove(&block)
            || (viewers && (!self.world_hidden || self.tunnel_shown))
        {
            return OffFrame::OnFrame;
        }
        let Some((xi, yi)) = self.slot_of_block(ws, block) else {
            return OffFrame::OnFrame;
        };
        // A re-mesh keeps the objects of a block already baked.
        let keeps = work == SlotWork::Mesh && self.blocks.get(&block).is_some_and(|b| b.baked);
        let Some(slot) = ws.streamer.window.slot(xi, yi) else {
            return OffFrame::OnFrame;
        };
        if keeps || !self.wants_objects(ws, xi, yi) {
            return OffFrame::OnFrame;
        }
        let spec = SlotSpec {
            block_x: slot.block_x,
            block_y: slot.block_y,
            lod_div: slot.lod_div,
            dir: slot.trans_dir,
        };
        let knobs = self.object_knobs(gpu);
        let key = BakeKey {
            spec,
            epoch: self.land.bake_epoch,
            knobs,
        };
        if let Some(done) = self.land.bakes_done.remove(&block) {
            if done.key == key {
                self.land.bakes_asked.remove(&block);
                return OffFrame::Ready(Box::new(done));
            }
        }
        if self.land.bakes_asked.get(&block) == Some(&key) {
            return OffFrame::Wait;
        }
        if self.land.bakes.is_none() {
            self.land.bakes = BakeWorker::start(self.land.bake_threads);
            self.land.bakes_failed = self.land.bakes.is_none();
        }
        let from = self.bake_from(store, knobs);
        let Some(worker) = self.land.bakes.as_ref() else {
            return OffFrame::OnFrame;
        };
        let viewer = ws.streamer.window.viewer_block().unwrap_or(block);
        let known = self.land.bake.pictures_known();
        worker.ask(
            BakeJob {
                key: key.clone(),
                from,
                known: Arc::new(known),
                land: ws.character.as_ref().map(|c| Arc::clone(c.land())),
            },
            viewer,
        );
        self.land.bakes_asked.insert(block, key);
        OffFrame::Wait
    }

    /// Whether block `block` (`id`), built with its objects, has its interior cells made ready
    /// for `land` off the frame, with its bake, rather than loaded on it now: while the landscape
    /// streams, for a block whose rooms `land` does not hold yet and whose bake is still being
    /// made.
    pub(super) fn cells_off_frame(
        &self,
        land: &Arc<DatLandSource>,
        block: (i32, i32),
        id: LandblockId,
    ) -> bool {
        self.cfg.stream_budget.is_some()
            && !land.holds_rooms_of(id)
            && self.land.bakes_asked.contains_key(&block)
    }

    /// What bakes off the frame are made from now, made again when it has changed.
    pub(super) fn bake_from(
        &mut self,
        store: &RetailDatStore,
        knobs: ObjectKnobs,
    ) -> Arc<BakeFrom> {
        let land = &mut self.land;
        let pictures = (
            land.bake.environment_texture_detail,
            land.bake.image_scale,
            store.highres_granted(),
        );
        let room_light = land.bake.room_light.clone();
        let same_light = |f: &BakeFrom| same_room_light(f.room_light.as_ref(), room_light.as_ref());
        if let Some(from) = land.bake_from.as_ref().filter(|f| {
            f.epoch == land.bake_epoch
                && f.knobs == knobs
                && f.pictures == pictures
                && same_light(f)
        }) {
            return Arc::clone(from);
        }
        let from = Arc::new(BakeFrom {
            epoch: land.bake_epoch,
            store: Arc::new(store.clone()),
            region: Arc::new((*land.region).clone()),
            ground: land.ground.as_ref().map(|g| Arc::new((**g).clone())),
            drawn: land.drawn,
            table: land.table.clone(),
            knobs,
            pictures,
            room_light,
            dressed: Arc::clone(&land.bake.dressed),
        });
        land.bake_from = Some(Arc::clone(&from));
        from
    }

    /// How many blocks' objects have been baked on the frame, and how many off it and finished
    /// on it.
    #[must_use]
    pub fn objects_baked(&self) -> (u64, u64) {
        self.land.objects_baked
    }

    /// Bake blocks' objects off the frame on `threads` threads (at least one) from here on,
    /// however many the machine has room for. Threads already baking finish what they hold and
    /// stop; the blocks they were asked for are asked of the new ones.
    pub fn bake_on_threads(&mut self, threads: usize) {
        self.land.bake_threads = Some(threads.max(1));
        self.land.bakes = None;
        self.land.bakes_failed = false;
        self.land.bakes_asked.clear();
    }

    /// How many blocks' objects are asked of the threads and not yet built.
    #[must_use]
    pub fn bakes_waiting(&self) -> usize {
        self.land.bakes_asked.len() + self.land.bakes_done.len()
    }

    /// How many threads bake blocks' objects off the frame: none before the first block is
    /// asked of them, or where not one could be started.
    #[must_use]
    pub fn bake_threads(&self) -> usize {
        self.land.bakes.as_ref().map_or(0, BakeWorker::threads)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block's pictures made a few at a time come back as made one by one: each the same, in
    /// the same order, however many threads make them.
    #[test]
    fn pictures_made_at_once_come_back_in_their_order() {
        let items: Vec<u32> = (0..23).collect();
        let one_by_one: Vec<u64> = items.iter().map(|&k| u64::from(k) * 7 + 1).collect();
        for threads in [1, 2, 3, 8, 64] {
            assert_eq!(
                in_parallel(&items, threads, |&k| u64::from(k) * 7 + 1),
                one_by_one,
                "{threads} threads"
            );
        }
        assert!(in_parallel(&[] as &[u32], 4, |&k| k).is_empty());
    }

    /// A job that comes to a meeting of `want` and waits there for the rest.
    struct Meeting {
        block: (i32, i32),
        here: Arc<(Mutex<usize>, Condvar)>,
        want: usize,
    }

    impl ForBlock for Meeting {
        fn block(&self) -> (i32, i32) {
            self.block
        }
    }

    /// Whether everyone came to `m`'s meeting while this one waited there.
    fn attend(m: Meeting, (): &mut ()) -> bool {
        let (lock, wake) = &*m.here;
        let mut here = lock.lock().unwrap_or_else(PoisonError::into_inner);
        *here += 1;
        wake.notify_all();
        // A guard against a hang, not a measure: made one at a time, the first job waits for
        // ever.
        let (here, waited) = wake
            .wait_timeout_while(here, std::time::Duration::from_secs(60), |n| *n < m.want)
            .unwrap_or_else(PoisonError::into_inner);
        drop(here);
        !waited.timed_out()
    }

    /// The blocks round a portal's arrival are baked side by side: each of a pool's threads takes
    /// a job while the others are still making theirs, so three jobs that each wait until all
    /// three are under way are all made.
    #[test]
    fn a_pool_of_threads_makes_its_jobs_side_by_side() {
        let pool = Pool::start("side by side", 3, || (), attend).expect("the threads start");
        assert_eq!(pool.threads, 3);
        let here = Arc::new((Mutex::new(0), Condvar::new()));
        for x in 0..3 {
            let job = Meeting {
                block: (x, 0),
                here: Arc::clone(&here),
                want: 3,
            };
            pool.ask(job, (0, 0));
        }
        let met: Vec<bool> = (0..3)
            .map(|_| pool.done.recv().expect("each job is made"))
            .collect();
        assert_eq!(met, [true; 3], "each job was under way with the other two");
    }

    /// What a tool's models wear is decoded off the frame with the rest, for a model standing
    /// outdoors and for one in a room: the texture swapped in, in its shift palette, and not the
    /// one it takes the place of.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_bake_decodes_what_its_models_wear() {
        use dereth_animation::parts::SurfaceOverrides;

        let store = dereth_dat::testing::open_store().expect("the retail dats");
        let detail = BakeCache::default().environment_texture_detail;
        let textures = TextureStore::with_environment_texture_detail(&store, detail);
        let region = world_region(&store).unwrap();
        let ground = ground_for(&store, &region, None).unwrap();
        let table = height_table(&region);
        let knobs = ObjectKnobs {
            part_degrades: true,
            degrade_levels: true,
            static_billboards: true,
            lod_object_guard: true,
        };
        let bake_with = |dressed: DressedModels| {
            let from = Arc::new(BakeFrom {
                epoch: 0,
                store: Arc::new(store.clone()),
                region: Arc::new(region.clone()),
                ground: None,
                drawn: ground.drawn,
                table: Box::new(table),
                knobs,
                pictures: (detail, dereth_render::texture::ImageScale::FullRes, false),
                room_light: None,
                dressed: Arc::new(dressed),
            });
            // Holtburg.
            let job = BakeJob {
                key: BakeKey {
                    spec: SlotSpec {
                        block_x: 0xA9,
                        block_y: 0xB4,
                        lod_div: 1,
                        dir: dereth_terrain::land::mesh::Direction::InViewerBlock,
                    },
                    epoch: 0,
                    knobs,
                },
                from,
                known: Arc::default(),
                land: None,
            };
            bake(
                job,
                &mut BakeCache::default(),
                &SharedPictures::default(),
                2,
            )
            .expect("the block's record")
        };
        let plain = bake_with(DressedModels::new());
        // A model of each kind, by one of its surfaces with a picture.
        let surface_of = |model: DataId| {
            let mut parts = dereth_client_runtime::models::resolve_parts(&store, model).into_iter();
            parts.find_map(|p| {
                build_gfxobj(&store, p.gfxobj)
                    .iter()
                    .filter_map(|g| g.surface)
                    .find_map(|s| Some((s, read_surface(&store, s)?.orig_texture_id?)))
            })
        };
        let outdoors = plain.objects.placed.items.iter().map(|i| i.0);
        let rooms = plain.objects.cells.as_ref().unwrap();
        let indoors = rooms
            .iter()
            .flat_map(|d| d.cell.static_objects.iter().map(|o| o.id));
        let picked = |mut models: Box<dyn Iterator<Item = DataId> + '_>| {
            models
                .find_map(|m| Some((m, surface_of(m)?)))
                .expect("a model with a picture")
        };
        let picked = [picked(Box::new(outdoors)), picked(Box::new(indoors))];
        // Each wears another texture, one a palette recolors, in a palette of its own.
        let other = store
            .ids_of(DbType::SurfaceTexture)
            .into_iter()
            .find(|t| {
                textures.is_palettised(*t).unwrap_or(false)
                    && picked.iter().all(|(_, (_, own))| own != t)
            })
            .expect("a texture a palette recolors");
        let own_colors = textures.texture_data_shifted(other, false, None).unwrap();
        let recolored = |base: DataId| {
            let recipe = PaletteComposition {
                base,
                ranges: Vec::new(),
                from_look: Vec::new(),
            };
            let shift = recipe.build(&textures)?.0;
            let data = textures
                .texture_data_shifted(other, false, Some(&shift))
                .ok()?;
            (data.levels != own_colors.levels).then_some((recipe, shift))
        };
        let (recipe, shift) = store
            .ids_of(DbType::Palette)
            .into_iter()
            .find_map(recolored)
            .expect("a palette that recolors it");
        let dressed = picked
            .iter()
            .map(|(model, (_, own))| {
                let wears = SurfaceOverrides {
                    texture_maps: vec![(*own, other)],
                    shift_palette: Some(recipe.base),
                    subpalettes: Vec::new(),
                };
                let parts = dereth_client_runtime::models::resolve_parts(&store, *model).len();
                (*model, vec![Some(wears); parts].into())
            })
            .collect();
        let made = bake_with(dressed).objects.textures;
        for (model, (surface, _)) in picked {
            let worn = PictureKey {
                surface,
                appearance: SurfaceAppearance {
                    texture: Some(other),
                    palette: Some(recipe.clone()),
                },
            };
            let (_, picture) = made
                .iter()
                .find(|(k, _)| *k == worn)
                .unwrap_or_else(|| panic!("{model}'s picture is not made off the frame"));
            let clip_map = read_surface(&store, surface).unwrap().surface_type
                & dereth_render::surface::surface_type::BASE1_CLIPMAP
                != 0;
            let drawn = textures
                .texture_data_shifted(other, clip_map, Some(&shift))
                .unwrap();
            assert_eq!(picture.data.levels, drawn.levels, "{model}'s picture");
        }
    }

    /// Blocks baked side by side share their pictures: a picture two bakes under way want is
    /// decoded once. A bake made from anything else decodes its own, and so does a bake after the
    /// last one under way has finished, the pictures being forgotten then.
    #[test]
    fn bakes_under_way_decode_each_picture_once_and_forget_it_when_done() {
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

        let shared: SharedPictures<u8, u32> = SharedPictures::default();
        let decodes = AtomicUsize::new(0);
        let decode = || {
            decodes.fetch_add(1, Relaxed);
            Some(7)
        };
        let (from, other) = (Arc::new(0), Arc::new(0));
        let picture = &PictureKey::from(DataId(0x0800_0001));
        {
            let _one = shared.enter(&from);
            let _two = shared.enter(&from);
            assert_eq!(shared.picture(&from, picture, decode).as_deref(), Some(&7));
            assert_eq!(shared.picture(&from, picture, decode).as_deref(), Some(&7));
            assert_eq!(decodes.load(Relaxed), 1, "two bakes under way, one decode");
            assert_eq!(shared.picture(&other, picture, decode).as_deref(), Some(&7));
            assert_eq!(decodes.load(Relaxed), 2, "made from something else");
        }
        let _three = shared.enter(&from);
        assert_eq!(shared.picture(&from, picture, decode).as_deref(), Some(&7));
        assert_eq!(
            decodes.load(Relaxed),
            3,
            "forgotten once no bake was under way"
        );
    }

    /// The threads that lowered themselves through the host's call, in
    /// [`background_threads_are_lowered_by_the_hosts_call`].
    static LOWERED: Mutex<Vec<std::thread::ThreadId>> = Mutex::new(Vec::new());

    fn lowered(id: std::thread::ThreadId) -> bool {
        LOWERED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&id)
    }

    /// A job that says which thread made it.
    struct Which((i32, i32));

    impl ForBlock for Which {
        fn block(&self) -> (i32, i32) {
            self.0
        }
    }

    /// The bake pool's threads, and the threads a bake makes its pictures on, lower themselves
    /// through the host's call as they start; a pool that is not the background's does not, nor
    /// does the thread that asks.
    #[test]
    fn background_threads_are_lowered_by_the_hosts_call() {
        fn record() {
            LOWERED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(std::thread::current().id());
        }
        crate::workers::lower_background_with(record);
        let made_on = |background: bool| {
            let pool = Pool::start_at(
                "which",
                1,
                background,
                || (),
                |_: Which, ()| std::thread::current().id(),
            )
            .expect("the thread starts");
            pool.ask(Which((0, 0)), (0, 0));
            pool.done.recv().expect("the job is made")
        };
        assert!(lowered(made_on(true)), "a background pool's thread");
        assert!(!lowered(made_on(false)), "another pool's thread");
        let items: Vec<u32> = (0..8).collect();
        let pictures = in_parallel(&items, 4, |_| std::thread::current().id());
        assert!(
            pictures.iter().all(|&id| lowered(id)),
            "the picture threads"
        );
        assert!(
            !lowered(std::thread::current().id()),
            "the thread that asked"
        );
    }

    /// What the frame is done with is let go of on the discards thread, not on the frame.
    #[test]
    fn what_the_frame_discards_is_dropped_on_the_discards_thread() {
        struct Tells(mpsc::Sender<Option<String>>);
        impl Drop for Tells {
            fn drop(&mut self) {
                let _ = self
                    .0
                    .send(std::thread::current().name().map(str::to_owned));
            }
        }
        let discards = Discards::start().expect("the thread starts");
        let (tell, told) = mpsc::channel();
        discards.discard(Box::new(Tells(tell)));
        // A guard against a hang, not a measure.
        let dropped_on = told
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("it is dropped");
        assert_eq!(dropped_on.as_deref(), Some("discards"));
    }

    /// The bake pool keeps a quarter of the machine, and at least two threads, for the frame:
    /// its bakes' pictures, each spread over up to [`PICTURE_SPREAD`] threads, never take more
    /// than the rest, past one bake of one picture at a time. A small machine bakes one block at a
    /// time a picture at a time; a larger one a few side by side, at most four.
    #[test]
    fn the_bake_pool_leaves_the_frame_its_share_of_the_machine() {
        for (cores, shape) in [
            (1, (1, 1)),
            (2, (1, 1)),
            (4, (1, 1)),
            (8, (1, 1)),
            (12, (1, 2)),
            (16, (1, 3)),
            (24, (2, 2)),
            (32, (3, 2)),
            (64, (4, 3)),
            (128, (4, 6)),
        ] {
            assert_eq!(pool_shape_for(cores), shape, "{cores} hardware threads");
            let (bakes, pictures) = shape;
            let kept = reserved_for(cores);
            assert!(kept >= 2 && kept * 4 >= cores, "{cores}: {kept} kept");
            assert!(
                bakes * pictures == 1 || bakes * pictures * PICTURE_SPREAD <= cores - kept,
                "{cores}: {bakes} bakes of {pictures} pictures leave {kept} threads"
            );
        }
        // Told how many bakes, each takes its share, and one picture at a time past it.
        assert_eq!(picture_threads_for(32, 1), 6);
        assert_eq!(picture_threads_for(32, 4), 1);
        assert_eq!(picture_threads_for(32, 9), 1);
        assert_eq!(picture_threads_for(8, 0), 1);
    }
}
