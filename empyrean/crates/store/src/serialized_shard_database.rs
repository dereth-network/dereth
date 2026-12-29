// Ported from ACE (ACEmulator), AGPL-3.0: Source/ACE.Database/SerializedShardDatabase.cs
//! `SerializedShardDatabase`: the database thread. The world hands it owned snapshots; the jobs run
//! in order on one thread; each job's callback comes back to the world, which runs it on its own
//! thread when it drains [`ShardHandle::take_completed`].
//!
//! ACE runs each queued `Task` and invokes its callback on the database thread. Here:
//! * callbacks are `Box<dyn FnOnce(&mut W, R) + Send>` and run on the world thread (`W` is the
//!   world type; empyrean-store does not depend on empyrean-world). DIVERGE (arch, the point of the design).
//! * The batched writer (carried from the v1 server): the thread takes every queued job, up to
//!   [`MERGE_LIMIT`], and runs them in one transaction; callbacks are released, in order, only after
//!   the commit, so a reported success is durable. ACE commits each save on its own.
//! * A failed commit stops the writer: the batch is rolled back, its write callbacks get `false`, and
//!   every later write is refused with `false` without running. Reads still run. ACE logs the
//!   exception and carries on (`DoWork` swallows it), which can lose writes silently.
//! * DIVERGE (V55): a batch that finds the disk full is not a failed commit. It is rolled back
//!   whole, and each of its jobs is tried once more, alone, in a transaction of its own, as ACE
//!   tries a failed save once more: a job that commits reports its result, and one that fails
//!   again reports `false` (the player is booted, as ACE boots for `BiotaSaveFailed`), with nothing
//!   of it written. The writer goes on, and the next batch runs as usual. Nothing of a batch or a
//!   job is ever written outside its transaction.
//! * A job that panics (ACE: throws) is logged and its callback is dropped, as in ACE's `DoWork`.
//! * The queue is unbounded, as ACE's `BlockingCollection` is.
//! * [`ShardHandle::synchronous`] runs each job inline, in its own batch, and queues the callback:
//!   tests stay deterministic and use no threads.
//!
//! [`ShardHandle::base_database`] is ACE's `BaseDatabase` for the synchronous calls the world makes
//! directly (landblock loads, houses, allegiances). It takes the same lock as the database thread,
//! so it waits for at most the batch in progress.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use empyrean_common::clock::Clock;
use empyrean_common::dotnet::datetime::TimeSpan;
use empyrean_entity::enums::AccessLevel;

use crate::entity::PossessedBiotas;
use crate::error::StoreError;
use crate::models::shard::{Biota, Character};
use crate::server_state::ServerStateChange;
use crate::shard_database::ShardDatabase;

/// The most jobs one transaction takes (v1's value).
pub const MERGE_LIMIT: usize = 64;

/// A callback the world runs, with the job's result.
pub type Callback<W, R> = Box<dyn FnOnce(&mut W, R) + Send>;

/// A finished job's world-side half.
pub type Completed<W> = Box<dyn FnOnce(&mut W) + Send>;

/// The shared database a [`ShardHandle`] and its thread use.
pub type SharedShard = Arc<Mutex<Box<dyn ShardDatabase>>>;

/// What a job left for the world.
enum Outcome<W> {
    /// A read: deliver whatever happens to the batch.
    Read(Option<Completed<W>>),
    /// A write: `ok` after a commit, `failed` (the callback with `false`) when the commit fails.
    Write {
        ok: Option<Completed<W>>,
        failed: Option<Completed<W>>,
    },
}

/// A job's database work. It runs again, alone, when its batch finds the disk full, so it keeps
/// its inputs; only the try that ends it has its outcome delivered.
type JobFn<W> = Box<dyn FnMut(&mut dyn ShardDatabase) -> Outcome<W> + Send>;

struct Job<W> {
    is_write: bool,
    run: JobFn<W>,
    /// The callback with `false`, for a write refused by a stopped writer.
    refuse: Option<Completed<W>>,
}

/// The completion that runs each of `all`, in order.
fn each<W: 'static>(all: Vec<Completed<W>>) -> Completed<W> {
    Box::new(move |w: &mut W| {
        for c in all {
            c(w);
        }
    })
}

/// The writes `jobs` as one, in order: one transaction takes them all, whatever batch they fall in.
fn as_one<W: 'static>(mut jobs: Vec<Job<W>>) -> Job<W> {
    let refuse = each(jobs.iter_mut().filter_map(|j| j.refuse.take()).collect());
    Job {
        is_write: true,
        run: Box::new(move |db| {
            let (mut done, mut undone) = (Vec::new(), Vec::new());
            for job in &mut jobs {
                match (job.run)(&mut *db) {
                    Outcome::Read(c) => done.extend(c),
                    Outcome::Write { ok, failed } => {
                        done.extend(ok);
                        undone.extend(failed);
                    }
                }
            }
            Outcome::Write {
                ok: Some(each(done)),
                failed: Some(each(undone)),
            }
        }),
        refuse: Some(refuse),
    }
}

/// A callback waiting for its job's result; taken by whichever completion is delivered.
type Slot<W, R> = Arc<Mutex<Option<Callback<W, R>>>>;

/// The completion that runs the callback in `slot` with `result`, if it is still there.
fn deliver<W: 'static, R: Send + 'static>(slot: &Slot<W, R>, result: R) -> Completed<W> {
    let slot = Arc::clone(slot);
    Box::new(move |w: &mut W| {
        let cb = slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(cb) = cb {
            cb(w, result);
        }
    })
}

struct Shared {
    queue_count: AtomicUsize,
    dead: AtomicBool,
    in_transaction: AtomicBool,
}

/// Watches the database thread from any thread (see [`ShardHandle::probe`]).
#[derive(Clone)]
pub struct WriterProbe(Arc<Shared>);

impl WriterProbe {
    /// Whether the database thread is inside a batch transaction.
    #[must_use]
    pub fn in_transaction(&self) -> bool {
        self.0.in_transaction.load(Ordering::SeqCst)
    }

    /// Whether a failed commit has stopped the writer.
    #[must_use]
    pub fn is_writer_stopped(&self) -> bool {
        self.0.dead.load(Ordering::SeqCst)
    }
}

impl std::fmt::Debug for WriterProbe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WriterProbe")
            .field("in_transaction", &self.in_transaction())
            .finish()
    }
}

enum Mode<W> {
    Threaded {
        tx: Option<Sender<Job<W>>>,
        worker: Option<JoinHandle<()>>,
    },
    Synchronous,
}

// ACE: SerializedShardDatabase
/// The world's handle on the database thread.
pub struct ShardHandle<W: 'static> {
    db: SharedShard,
    clock: Arc<dyn Clock>,
    shared: Arc<Shared>,
    mode: Mode<W>,
    /// The writes [`ShardHandle::together`] keeps back; `None` outside it.
    held: RefCell<Option<Vec<Job<W>>>>,
    done_tx: Sender<Completed<W>>,
    done_rx: Receiver<Completed<W>>,
}

impl<W: 'static> std::fmt::Debug for ShardHandle<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShardHandle")
            .field("threaded", &matches!(self.mode, Mode::Threaded { .. }))
            .field(
                "queue_count",
                &self.shared.queue_count.load(Ordering::Relaxed),
            )
            .field("dead", &self.shared.dead.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

fn lock(db: &SharedShard) -> MutexGuard<'_, Box<dyn ShardDatabase>> {
    db.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What one try at a batch left for a job.
enum Ran<W> {
    Refused,
    Ran(Outcome<W>),
}

/// One try at a batch: begin, every job (a panicking job is logged and dropped), commit. Returns
/// the completions in job order. A batch (not `alone`) that finds the disk full returns the error
/// instead, with nothing of it written and nothing delivered: its jobs are to be tried again, each
/// `alone`, and a job tried alone always ends.
fn attempt<W>(
    db: &mut dyn ShardDatabase,
    shared: &Shared,
    jobs: &mut [Job<W>],
    alone: bool,
) -> Result<Vec<Completed<W>>, StoreError> {
    let dead = shared.dead.load(Ordering::SeqCst);
    let tried_alone_next = |e: &StoreError| !alone && !dead && e.is_disk_full();

    let began = match if alone {
        db.begin_retry()
    } else {
        db.begin_batch()
    } {
        Ok(()) => true,
        Err(e) if tried_alone_next(&e) => return Err(e),
        Err(e) => {
            log::error!("[DATABASE] could not begin a transaction: {e}");
            false
        }
    };
    shared.in_transaction.store(began, Ordering::SeqCst);

    let mut out: Vec<Ran<W>> = Vec::with_capacity(jobs.len());
    for job in jobs.iter_mut() {
        if job.is_write && (dead || !began) {
            out.push(Ran::Refused);
            continue;
        }
        match catch_unwind(AssertUnwindSafe(|| (job.run)(&mut *db))) {
            Ok(outcome) => out.push(Ran::Ran(outcome)),
            Err(panic) => {
                let msg = panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap_or("(non-string panic)");
                // perhaps add failure callbacks?
                // swallow for now.  can't block other db work because 1 fails.
                log::error!("[DATABASE] DoWork task failed with exception: {msg}");
                out.push(Ran::Ran(Outcome::Read(None)));
            }
        }
    }

    let committed = if began {
        match db.commit_batch() {
            Ok(()) => true,
            Err(e) if tried_alone_next(&e) => {
                shared.in_transaction.store(false, Ordering::SeqCst);
                return Err(e);
            }
            Err(e) if alone && e.is_disk_full() => {
                // A save that found the disk full has logged its own failure; the commit's own
                // failure has not.
                if !matches!(e, StoreError::BatchAbandoned { .. }) {
                    log::error!("[DATABASE] commit failed: {e}");
                }
                false
            }
            Err(e) => {
                log::error!("[DATABASE] commit failed, the database writer is stopped: {e}");
                shared.dead.store(true, Ordering::SeqCst);
                false
            }
        }
    } else {
        false
    };
    shared.in_transaction.store(false, Ordering::SeqCst);

    let mut completions = Vec::with_capacity(out.len());
    for (job, ran) in jobs.iter_mut().zip(out) {
        match ran {
            Ran::Refused => completions.extend(job.refuse.take()),
            Ran::Ran(Outcome::Read(c)) => completions.extend(c),
            Ran::Ran(Outcome::Write { ok, failed }) => {
                completions.extend(if committed { ok } else { failed });
            }
        }
    }
    Ok(completions)
}

/// Runs one batch. When it finds the disk full, its jobs are tried once more, each alone, in
/// order (ACE saves each save on its own and tries a failed one once more). Returns the
/// completions in job order.
fn run_batch<W>(db: &SharedShard, shared: &Shared, mut jobs: Vec<Job<W>>) -> Vec<Completed<W>> {
    shared.queue_count.fetch_sub(jobs.len(), Ordering::SeqCst);
    let tried = attempt(lock(db).as_mut(), shared, &mut jobs, false);
    match tried {
        Ok(completions) => completions,
        Err(_) => {
            let mut completions = Vec::with_capacity(jobs.len());
            for job in jobs.chunks_mut(1) {
                let tried = attempt(lock(db).as_mut(), shared, job, true);
                completions.extend(tried.unwrap_or_else(|_| unreachable!("a job alone ends")));
            }
            completions
        }
    }
}

fn worker_loop<W>(
    db: SharedShard,
    shared: Arc<Shared>,
    rx: Receiver<Job<W>>,
    done_tx: Sender<Completed<W>>,
) {
    // ACE: SerializedShardDatabase.DoWork
    let mut pending: VecDeque<Job<W>> = VecDeque::new();
    loop {
        if pending.is_empty() {
            match rx.recv() {
                Ok(job) => pending.push_back(job),
                Err(_) => break, // _queue is empty and CompleteForAdding has been called -- we're done here
            }
        }
        while pending.len() < MERGE_LIMIT {
            match rx.try_recv() {
                Ok(job) => pending.push_back(job),
                Err(_) => break,
            }
        }
        let take = pending.len().min(MERGE_LIMIT);
        let batch: Vec<Job<W>> = pending.drain(..take).collect();
        for c in run_batch(&db, &shared, batch) {
            // The world may already be gone at shutdown; nothing to deliver to then.
            let _ = done_tx.send(c);
        }
    }
}

impl<W: 'static> ShardHandle<W> {
    fn with_mode(db: Box<dyn ShardDatabase>, clock: Arc<dyn Clock>, threaded: bool) -> Self {
        let (done_tx, done_rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            queue_count: AtomicUsize::new(0),
            dead: AtomicBool::new(false),
            in_transaction: AtomicBool::new(false),
        });
        let db: SharedShard = Arc::new(Mutex::new(db));
        let mode = if threaded {
            Mode::Threaded {
                tx: None,
                worker: None,
            }
        } else {
            Mode::Synchronous
        };
        Self {
            db,
            clock,
            shared,
            mode,
            held: RefCell::new(None),
            done_tx,
            done_rx,
        }
    }

    // ACE: SerializedShardDatabase.SerializedShardDatabase
    /// A handle whose jobs run on a database thread (call [`ShardHandle::start`]).
    #[must_use]
    pub fn new(shard_database: Box<dyn ShardDatabase>, clock: Arc<dyn Clock>) -> Self {
        Self::with_mode(shard_database, clock, true)
    }

    /// A handle that runs every job inline, in its own transaction, and queues its callback.
    #[must_use]
    pub fn synchronous(shard_database: Box<dyn ShardDatabase>, clock: Arc<dyn Clock>) -> Self {
        Self::with_mode(shard_database, clock, false)
    }

    // ACE: SerializedShardDatabase.Start
    /// Starts the database thread ("Serialized Shard Database"). No effect in synchronous mode or
    /// when already started.
    ///
    /// # Panics
    /// If the thread cannot be spawned.
    pub fn start(&mut self) {
        if let Mode::Threaded { tx, worker } = &mut self.mode {
            if worker.is_some() {
                return;
            }
            let (job_tx, job_rx) = mpsc::channel::<Job<W>>();
            let db = Arc::clone(&self.db);
            let shared = Arc::clone(&self.shared);
            let done_tx = self.done_tx.clone();
            let handle = std::thread::Builder::new()
                .name("Serialized Shard Database".into())
                .spawn(move || worker_loop(db, shared, job_rx, done_tx))
                .expect("spawn the database thread");
            *tx = Some(job_tx);
            *worker = Some(handle);
        }
    }

    // ACE: SerializedShardDatabase.Stop
    /// Finishes the queued jobs and stops the thread.
    ///
    /// Not ACE: writes [`Self::together`] still keeps back are refused, since not all of them have
    /// come.
    pub fn stop(&mut self) {
        let held = self.held.get_mut().as_mut().map(std::mem::take);
        self.refuse(held.unwrap_or_default());
        if let Mode::Threaded { tx, worker } = &mut self.mode {
            tx.take(); // _queue.CompleteAdding();
            if let Some(w) = worker.take() {
                let _ = w.join();
            }
        }
    }

    /// The callbacks of the jobs that finished since the last call, in order. The world runs each
    /// with itself: `for c in handle.take_completed() { c(world) }`.
    pub fn take_completed(&self) -> Vec<Completed<W>> {
        self.done_rx.try_iter().collect()
    }

    /// Runs every finished callback on `w`, in order (when the handle is not part of `W`).
    pub fn drain(&self, w: &mut W) {
        for c in self.take_completed() {
            c(w);
        }
    }

    /// Whether a failed commit has stopped the writer.
    #[must_use]
    pub fn is_writer_stopped(&self) -> bool {
        self.shared.dead.load(Ordering::SeqCst)
    }

    /// Whether the database thread is inside a batch transaction (for the durability gate).
    #[must_use]
    pub fn in_transaction(&self) -> bool {
        self.shared.in_transaction.load(Ordering::SeqCst)
    }

    /// A handle another thread can hold to watch the writer (for the durability gate).
    #[must_use]
    pub fn probe(&self) -> WriterProbe {
        WriterProbe(Arc::clone(&self.shared))
    }

    // ACE: SerializedShardDatabase.BaseDatabase
    /// ACE's `BaseDatabase`: the database for a direct, synchronous call.
    pub fn base_database(&self) -> MutexGuard<'_, Box<dyn ShardDatabase>> {
        lock(&self.db)
    }

    /// Not ACE: runs `f` and queues the writes it makes as one job, so a server that stops has
    /// written all of them or none. Its reads are queued as they come. If `f` panics, its writes
    /// are refused as a stopped writer refuses them, and the panic goes on. `shard` is where `w`
    /// has this handle. A call inside another adds to that one's job.
    ///
    /// # Panics
    /// When `f` does.
    pub fn together<R>(w: &mut W, shard: fn(&W) -> &Self, f: impl FnOnce(&mut W) -> R) -> R {
        if shard(w).held.borrow().is_some() {
            return f(w);
        }
        *shard(w).held.borrow_mut() = Some(Vec::new());
        let ended = catch_unwind(AssertUnwindSafe(|| f(&mut *w)));
        let shard = shard(w);
        let held = shard.held.borrow_mut().take().unwrap_or_default();
        match ended {
            Ok(r) => {
                if !held.is_empty() {
                    shard.enqueue(as_one(held));
                }
                r
            }
            Err(panic) => {
                shard.refuse(held);
                resume_unwind(panic)
            }
        }
    }

    /// Not ACE: calls back whether the job this is queued in ([`Self::together`]) was written.
    pub fn confirm(&self, callback: Callback<W, bool>) {
        self.write(|_| true, Some(callback));
    }

    /// Runs none of `jobs`; their callbacks get `false`.
    fn refuse(&self, jobs: Vec<Job<W>>) {
        if jobs.is_empty() {
            return;
        }
        log::error!("[DATABASE] {} writes were dropped unfinished", jobs.len());
        for refused in jobs.into_iter().filter_map(|j| j.refuse) {
            let _ = self.done_tx.send(refused);
        }
    }

    fn enqueue(&self, job: Job<W>) {
        if job.is_write {
            if let Some(held) = self.held.borrow_mut().as_mut() {
                held.push(job);
                return;
            }
        }
        self.shared.queue_count.fetch_add(1, Ordering::SeqCst);
        match &self.mode {
            Mode::Synchronous => {
                for c in run_batch(&self.db, &self.shared, vec![job]) {
                    let _ = self.done_tx.send(c);
                }
            }
            Mode::Threaded { tx: Some(tx), .. } => {
                if let Err(mpsc::SendError(job)) = tx.send(job) {
                    self.shared.queue_count.fetch_sub(1, Ordering::SeqCst);
                    log::error!("[DATABASE] the database thread is gone; a job was dropped");
                    if let Some(r) = job.refuse {
                        let _ = self.done_tx.send(r);
                    }
                }
            }
            Mode::Threaded { tx: None, .. } => {
                // ACE's BlockingCollection accepts tasks before Start; they run once it starts.
                // A handle that was never started (or was stopped) runs nothing.
                self.shared.queue_count.fetch_sub(1, Ordering::SeqCst);
                log::error!(
                    "[DATABASE] job submitted while the database thread is not running; dropped"
                );
                if let Some(r) = job.refuse {
                    let _ = self.done_tx.send(r);
                }
            }
        }
    }

    fn read<R: Send + 'static>(
        &self,
        mut f: impl FnMut(&mut dyn ShardDatabase) -> R + Send + 'static,
        callback: Option<Callback<W, R>>,
    ) {
        let has_callback = callback.is_some();
        let slot: Slot<W, R> = Arc::new(Mutex::new(callback));
        let run: JobFn<W> = Box::new(move |db| {
            let result = f(db);
            Outcome::Read(has_callback.then(|| deliver(&slot, result)))
        });
        self.enqueue(Job {
            is_write: false,
            run,
            refuse: None,
        });
    }

    /// Queues a write. `f` may run twice (a batch that finds the disk full is tried again, a job
    /// at a time), so it works on copies of what it saves.
    fn write(
        &self,
        mut f: impl FnMut(&mut dyn ShardDatabase) -> bool + Send + 'static,
        callback: Option<Callback<W, bool>>,
    ) {
        let slot: Slot<W, bool> = Arc::new(Mutex::new(callback));
        let refuse = deliver(&slot, false);
        let run: JobFn<W> = Box::new(move |db| {
            let result = f(db);
            Outcome::Write {
                ok: Some(deliver(&slot, result)),
                failed: Some(deliver(&slot, false)),
            }
        });
        self.enqueue(Job {
            is_write: true,
            run,
            refuse: Some(refuse),
        });
    }

    // ACE: SerializedShardDatabase.QueueCount
    /// Jobs queued and not yet started.
    #[must_use]
    pub fn queue_count(&self) -> i32 {
        i32::try_from(self.shared.queue_count.load(Ordering::SeqCst)).unwrap_or(i32::MAX)
    }

    // ACE: SerializedShardDatabase.GetCurrentQueueWaitTime
    /// Measures how long a job waits in the queue.
    pub fn get_current_queue_wait_time(&self, callback: Option<Callback<W, TimeSpan>>) {
        let clock = Arc::clone(&self.clock);
        let initial_call_time = clock.utc_now();
        self.read(move |_| clock.utc_now() - initial_call_time, callback);
    }

    // ACE: SerializedShardDatabase.GetMaxGuidFoundInRange
    /// Will return `u32::MAX` if no records were found within the range provided.
    pub fn get_max_guid_found_in_range(
        &self,
        min: u32,
        max: u32,
        callback: Option<Callback<W, u32>>,
    ) {
        self.read(move |db| db.get_max_guid_found_in_range(min, max), callback);
    }

    // ACE: SerializedShardDatabase.GetSequenceGaps
    /// Available ids, as gaps in the id sequence after `min`.
    pub fn get_sequence_gaps(
        &self,
        min: u32,
        limit_available_ids_returned: u32,
        callback: Option<Callback<W, Vec<(u32, u32)>>>,
    ) {
        self.read(
            move |db| db.get_sequence_gaps(min, limit_available_ids_returned),
            callback,
        );
    }

    // ACE: SerializedShardDatabase.SaveBiota
    /// Saves a snapshot of an entity biota.
    pub fn save_biota(&self, biota: empyrean_entity::Biota, callback: Option<Callback<W, bool>>) {
        self.write(move |db| db.save_biota(&mut biota.clone(), false), callback);
    }

    // ACE: SerializedShardDatabase.SaveBiotasInParallel
    /// Saves snapshots of several entity biotas.
    pub fn save_biotas_in_parallel(
        &self,
        biotas: Vec<empyrean_entity::Biota>,
        callback: Option<Callback<W, bool>>,
        do_not_add_to_cache: bool,
    ) {
        self.write(
            move |db| db.save_biotas_in_parallel(&mut biotas.clone(), do_not_add_to_cache),
            callback,
        );
    }

    // ACE: SerializedShardDatabase.RemoveBiota
    pub fn remove_biota(&self, id: u32, callback: Option<Callback<W, bool>>) {
        self.write(move |db| db.remove_biota(id), callback);
    }

    // ACE: SerializedShardDatabase.RemoveBiota
    /// `RemoveBiota` with ACE's performance report: the time queued and the time taken.
    pub fn remove_biota_timed(
        &self,
        id: u32,
        callback: Option<Callback<W, bool>>,
        performance_results: Option<Callback<W, (TimeSpan, TimeSpan)>>,
    ) {
        let clock = Arc::clone(&self.clock);
        let initial_call_time = clock.utc_now();
        let times = Arc::new(Mutex::new((TimeSpan::ZERO, TimeSpan::ZERO)));
        let times_w = Arc::clone(&times);
        let callback: Option<Callback<W, bool>> = Some(Box::new(move |w: &mut W, result: bool| {
            if let Some(cb) = callback {
                cb(w, result);
            }
            let t = *times
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(p) = performance_results {
                p(w, t);
            }
        }));
        self.write(
            move |db| {
                let task_start_time = clock.utc_now();
                let result = db.remove_biota(id);
                let task_completed_time = clock.utc_now();
                *times_w
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = (
                    task_start_time - initial_call_time,
                    task_completed_time - task_start_time,
                );
                result
            },
            callback,
        );
    }

    // ACE: SerializedShardDatabase.RemoveBiotasInParallel
    pub fn remove_biotas_in_parallel(
        &self,
        ids: Vec<u32>,
        callback: Option<Callback<W, bool>>,
        performance_results: Option<Callback<W, (TimeSpan, TimeSpan)>>,
    ) {
        let clock = Arc::clone(&self.clock);
        let initial_call_time = clock.utc_now();
        let times = Arc::new(Mutex::new((TimeSpan::ZERO, TimeSpan::ZERO)));
        let times_w = Arc::clone(&times);
        let callback: Option<Callback<W, bool>> = Some(Box::new(move |w: &mut W, result: bool| {
            if let Some(cb) = callback {
                cb(w, result);
            }
            let t = *times
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(p) = performance_results {
                p(w, t);
            }
        }));
        self.write(
            move |db| {
                let task_start_time = clock.utc_now();
                let result = db.remove_biotas_in_parallel(&ids);
                let task_completed_time = clock.utc_now();
                *times_w
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = (
                    task_start_time - initial_call_time,
                    task_completed_time - task_start_time,
                );
                result
            },
            callback,
        );
    }

    // ACE: SerializedShardDatabase.GetPossessedBiotasInParallel
    pub fn get_possessed_biotas_in_parallel(
        &self,
        id: u32,
        callback: Option<Callback<W, PossessedBiotas>>,
    ) {
        self.read(move |db| db.get_possessed_biotas_in_parallel(id), callback);
    }

    // ACE: SerializedShardDatabase.GetInventoryInParallel
    pub fn get_inventory_in_parallel(
        &self,
        parent_id: u32,
        included_nested_items: bool,
        callback: Option<Callback<W, Vec<Biota>>>,
    ) {
        self.read(
            move |db| db.get_inventory_in_parallel(parent_id, included_nested_items),
            callback,
        );
    }

    // ACE: SerializedShardDatabase.IsCharacterNameAvailable
    pub fn is_character_name_available(&self, name: String, callback: Option<Callback<W, bool>>) {
        self.read(move |db| db.is_character_name_available(&name), callback);
    }

    // ACE: SerializedShardDatabase.GetCharacters
    pub fn get_characters(
        &self,
        account_id: u32,
        include_deleted: bool,
        callback: Option<Callback<W, Vec<Character>>>,
    ) {
        self.read(
            move |db| db.get_characters(account_id, include_deleted),
            callback,
        );
    }

    // ACE: SerializedShardDatabase.GetCharacter
    pub fn get_character(
        &self,
        character_id: u32,
        callback: Option<Callback<W, Option<Character>>>,
    ) {
        self.read(move |db| db.get_character(character_id), callback);
    }

    // ACE: SerializedShardDatabase.SaveCharacter
    /// Saves a snapshot of a character.
    pub fn save_character(&self, character: Character, callback: Option<Callback<W, bool>>) {
        self.write(move |db| db.save_character(&character), callback);
    }

    /// Not ACE: queues one change of what the shard keeps for the whole server.
    pub fn change_server_state(&self, change: ServerStateChange) {
        self.write(
            move |db| match db.change_server_state(&change) {
                Ok(()) => true,
                Err(e) => {
                    log::error!("[DATABASE] {change:?} was not saved: {e}");
                    false
                }
            },
            None,
        );
    }

    /// Not ACE: takes a quest off a character who isn't in the world, in the queue's turn, so after
    /// any save the character left behind.
    pub fn erase_character_quest(&self, character_id: u32, quest_name: String) {
        self.write(
            move |db| {
                let Some(mut character) = db.get_character(character_id) else {
                    return true;
                };
                !character.erase_quest(&quest_name) || db.save_character(&character)
            },
            None,
        );
    }

    // ACE: SerializedShardDatabase.RenameCharacter
    /// Renames and saves a snapshot of a character. The world's own copy is not renamed (ACE
    /// renames the shared object); the caller sets the name on its copy.
    pub fn rename_character(
        &self,
        character: Character,
        new_name: String,
        callback: Option<Callback<W, bool>>,
    ) {
        self.write(
            move |db| db.rename_character(&mut character.clone(), &new_name),
            callback,
        );
    }

    // ACE: SerializedShardDatabase.SetCharacterAccessLevelByName
    /// Not implemented in ACE either.
    ///
    /// # Panics
    /// Always: ACE throws `NotImplementedException` ("TODO").
    pub fn set_character_access_level_by_name(
        &self,
        _name: &str,
        _access_level: AccessLevel,
        _callback: Option<Callback<W, u32>>,
    ) {
        // TODO
        panic!("NotImplementedException: SerializedShardDatabase.SetCharacterAccessLevelByName");
    }

    // ACE: SerializedShardDatabase.AddCharacterInParallel
    /// Saves a new character: its biota, its possessions, then the character (all snapshots).
    pub fn add_character_in_parallel(
        &self,
        biota: empyrean_entity::Biota,
        possessions: Vec<empyrean_entity::Biota>,
        character: Character,
        callback: Option<Callback<W, bool>>,
    ) {
        self.write(
            move |db| {
                db.add_character_in_parallel(
                    &mut biota.clone(),
                    &mut possessions.clone(),
                    &character,
                )
            },
            callback,
        );
    }
}

impl<W: 'static> Drop for ShardHandle<W> {
    fn drop(&mut self) {
        self.stop();
    }
}
