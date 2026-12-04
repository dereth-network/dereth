//! Building compressed textures' mip chains off the main thread.
//!
//! A DXT texture's system-memory mip chain is built on the CPU by a bit-exact port of the D3DX9
//! encoder (`dereth_render::mip::compressed_system_chain`), as retail built it: Direct3D 9 could not
//! generate mips for compressed formats itself. It is by far the largest part of making a
//! landblock's objects the first time their textures are seen -- several milliseconds a texture --
//! and it is a pure function of the one decoded level. So the landscape asks for it here instead
//! of running it in the upload: a texture whose chain is not ready is requested and reported
//! pending, and meanwhile drawn by its one level, uploaded as it is under its provisional key
//! (`dereth_render::TextureKey::provisional`); the landblock that wanted it is baked again once
//! the chain is ready, and the upload then hands the device the finished chain, which skips its
//! own build. The bytes are the ones the upload would have made.
//!
//! Below full texture detail the level is first halved to the image scale, by the same codec and
//! as costly: that is done here too ([`MipWorker::prepare_scaled`]), so a landblock baked again
//! while its chains are built does not halve its pictures on the frame each time.
//!
//! One worker thread; the chain build spreads each large level over a few more threads itself.
//! Finished chains are kept for the session, so a texture's chain is built once however often its
//! texture is released and made again.
//!
//! The server objects' pictures share the kept chains ([`Chains::Kept`]) without waiting on the
//! thread: an object is drawn from its first frame with its finished chain, so a chain it needs is
//! made on the frame that builds the object, as the upload would make it. The chains the objects
//! about to be built will need (those the frame's waiting object messages create, and a dispatch's
//! new objects) are made together first, across threads, and joined before the first of them is
//! built ([`build_chains`]); a chain kept from before is taken as it is.
//!
//! When the image scale changes, the chains of every other scale are let go
//! ([`MipWorker::keep_scales`]): nothing asks for them any more. A chain still being made is
//! made, and handed to nobody's store once it is done.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::sync::Arc;

use dereth_primitives::{TextureData, TextureFormat};
use dereth_render::texture::ImageScale;

/// A chain's identity: the texture's cache key and the image scale its level was made at.
pub type ChainKey = (u64, u32);

/// What [`MipWorker::prepare`] has for a texture.
#[derive(Debug)]
pub enum Prepared {
    /// The texture needs no chain from the CPU; upload it as it is.
    NotNeeded,
    /// The finished chain: upload this instead.
    Ready(Arc<TextureData>),
    /// Requested and not finished; try again later.
    Pending,
}

type Job = (ChainKey, TextureData, ImageScale);

/// Where a compressed texture's mip chain comes from when its upload would build one.
#[derive(Debug)]
pub enum Chains<'a> {
    /// Built in the upload.
    Inline,
    /// Taken from the worker's kept chains where it has one; made on the frame otherwise, and
    /// kept.
    Kept(&'a mut MipWorker),
    /// Asked of the worker, the texture drawn by its one level until the chain is done.
    Deferred(&'a mut MipWorker),
}

impl<'a> From<Option<&'a mut MipWorker>> for Chains<'a> {
    fn from(defer: Option<&'a mut MipWorker>) -> Self {
        defer.map_or(Self::Inline, Self::Deferred)
    }
}

impl Chains<'_> {
    /// The same, borrowed again for one call.
    pub fn reborrow(&mut self) -> Chains<'_> {
        match self {
            Self::Inline => Chains::Inline,
            Self::Kept(w) => Chains::Kept(w),
            Self::Deferred(w) => Chains::Deferred(w),
        }
    }

    /// Whether a texture whose chain is not ready is drawn provisionally.
    #[must_use]
    pub fn defers(&self) -> bool {
        matches!(self, Self::Deferred(_))
    }
}

/// What making compressed textures' chains for the server objects has counted.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeptChainStats {
    /// Chains made together ahead of a dispatch's objects ([`build_chains`]).
    pub built_ahead: u64,
    /// Chains made on the frame, one at a time, while an object was built.
    pub built_on_frame: u64,
    /// Chains an object took from those kept.
    pub reused: u64,
}

/// `scale_surface` then `compressed_system_chain`: the chain the upload would make of `data`
/// halved to `scale`, which is what the worker makes. `None` where it makes none.
fn make_chain(data: &TextureData, scale: ImageScale) -> Option<TextureData> {
    dereth_render::texture::scale_surface(data, scale)
        .ok()
        .and_then(|scaled| {
            dereth_render::mip::compressed_system_chain(&scaled)
                .ok()
                .flatten()
        })
}

/// Make each of `jobs`' chains (a key, the picture's one level and the scale it is halved to)
/// across up to `threads` threads, all of them joined before this returns, and keep them in
/// `worker`. A key the worker has kept or is making already is skipped, and so is a repeated one.
/// Returns how many were made.
pub fn build_chains(
    worker: &mut MipWorker,
    jobs: Vec<(ChainKey, TextureData, ImageScale)>,
    threads: usize,
) -> usize {
    let mut seen = HashSet::new();
    let jobs: Vec<_> = jobs
        .into_iter()
        .filter(|(key, data, _)| {
            MipWorker::needs_chain(data)
                && !worker.ready.contains_key(key)
                && !worker.failed.contains(key)
                && !worker.in_flight.contains(key)
                && seen.insert(*key)
        })
        .collect();
    if jobs.is_empty() {
        return 0;
    }
    let threads = threads.clamp(1, jobs.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut made: Vec<(ChainKey, Option<TextureData>)> = Vec::with_capacity(jobs.len());
    std::thread::scope(|scope| {
        let work = || {
            let mut out = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((key, data, scale)) = jobs.get(i) else {
                    break;
                };
                out.push((*key, make_chain(data, *scale)));
            }
            out
        };
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        made.extend(work());
        for t in others {
            // A thread that panicked made nothing it could hand back; those pictures' chains are
            // made on the frame instead.
            if let Ok(out) = t.join() {
                made.extend(out);
            }
        }
    });
    let mut n = 0;
    for (key, chain) in made {
        match chain {
            Some(c) => {
                if worker.keeps(key) {
                    worker.ready.entry(key).or_insert_with(|| Arc::new(c));
                }
                n += 1;
            }
            None => {
                worker.failed.insert(key);
            }
        }
    }
    worker.kept_stats.built_ahead += n as u64;
    n
}
type Done = (ChainKey, Option<TextureData>);

/// The worker thread and the chains it has made.
#[derive(Debug)]
pub struct MipWorker {
    jobs: Option<mpsc::Sender<Job>>,
    done: mpsc::Receiver<Done>,
    thread: Option<std::thread::JoinHandle<()>>,
    // ORDER-OK: looked up by key only.
    ready: HashMap<ChainKey, Arc<TextureData>>,
    /// Chains that failed to build: the upload is left to make them, and to report the error.
    failed: HashSet<ChainKey>,
    in_flight: HashSet<ChainKey>,
    /// Keys reported pending since the last [`Self::take_requested`].
    requested: Vec<ChainKey>,
    /// What the server objects' chains have counted.
    kept_stats: KeptChainStats,
    /// The image scales chains are kept at, once they are named ([`Self::keep_scales`]); a chain
    /// of any other is made and handed out, and not kept.
    scales: Option<Vec<u32>>,
}

impl MipWorker {
    /// Start the worker thread.
    #[must_use]
    pub fn new() -> Self {
        let (jobs, rx) = mpsc::channel::<Job>();
        let (tx, done) = mpsc::channel::<Done>();
        let thread = crate::workers::spawn("dere mip chains", move || {
            for (key, data, scale) in rx {
                let chain = make_chain(&data, scale);
                if tx.send((key, chain)).is_err() {
                    break;
                }
            }
        })
        .ok();
        Self {
            jobs: thread.is_some().then_some(jobs),
            done,
            thread,
            ready: HashMap::new(),
            failed: HashSet::new(),
            in_flight: HashSet::new(),
            requested: Vec::new(),
            kept_stats: KeptChainStats::default(),
            scales: None,
        }
    }

    /// Whether `data` is a texture the upload would build a CPU chain for: one level of a
    /// block-compressed format.
    #[must_use]
    pub fn needs_chain(data: &TextureData) -> bool {
        data.levels.len() == 1
            && matches!(
                data.format,
                TextureFormat::Bc1
                    | TextureFormat::Bc2
                    | TextureFormat::Bc3
                    | TextureFormat::Bc2Premultiplied
                    | TextureFormat::Bc3Premultiplied
            )
    }

    /// Collect the chains the worker has finished.
    pub fn poll(&mut self) {
        while let Ok((key, chain)) = self.done.try_recv() {
            self.in_flight.remove(&key);
            match chain {
                Some(c) if self.keeps(key) => {
                    self.ready.insert(key, Arc::new(c));
                }
                Some(_) => {}
                None => {
                    self.failed.insert(key);
                }
            }
        }
    }

    /// The chain for `data` under `key`: ready, not needed, or requested now and pending.
    pub fn prepare(&mut self, key: ChainKey, data: &TextureData) -> Prepared {
        self.prepare_scaled(key, data, ImageScale::FullRes)
    }

    /// The chain for `data` halved to `scale` ([`dereth_render::texture::scale_surface`]) under
    /// `key`, whose scale is `scale`'s: ready, not needed, or requested now and pending. The
    /// halving is the worker's, with the chain.
    pub fn prepare_scaled(
        &mut self,
        key: ChainKey,
        data: &TextureData,
        scale: ImageScale,
    ) -> Prepared {
        if !Self::needs_chain(data) || self.failed.contains(&key) {
            return Prepared::NotNeeded;
        }
        if let Some(c) = self.ready.get(&key) {
            return Prepared::Ready(Arc::clone(c));
        }
        let Some(jobs) = self.jobs.as_ref() else {
            return Prepared::NotNeeded;
        };
        if self.in_flight.insert(key) && jobs.send((key, data.clone(), scale)).is_err() {
            // The worker is gone; build it the ordinary way.
            self.in_flight.remove(&key);
            return Prepared::NotNeeded;
        }
        self.requested.push(key);
        Prepared::Pending
    }

    /// Take `chain`, built elsewhere from the same level, as the chain for `key`.
    pub fn offer(&mut self, key: ChainKey, chain: Arc<TextureData>) {
        if !self.failed.contains(&key) && self.keeps(key) {
            self.ready.entry(key).or_insert(chain);
        }
    }

    /// Whether every one of `keys` has finished (built or failed).
    #[must_use]
    pub fn all_done(&self, keys: &[ChainKey]) -> bool {
        keys.iter().all(|k| !self.in_flight.contains(k))
    }

    /// The keys reported pending since the last call.
    pub fn take_requested(&mut self) -> Vec<ChainKey> {
        std::mem::take(&mut self.requested)
    }

    /// [`Chains::Kept`]'s chain for `data` under `key`: the one kept, else made now and kept;
    /// `None` where `data` needs none, or its chain will not build (the upload then reports why).
    pub fn kept_chain(&mut self, key: ChainKey, data: &TextureData) -> Option<Arc<TextureData>> {
        if !Self::needs_chain(data) || self.failed.contains(&key) {
            return None;
        }
        if let Some(c) = self.ready.get(&key) {
            self.kept_stats.reused += 1;
            return Some(Arc::clone(c));
        }
        let chain = Arc::new(
            dereth_render::mip::compressed_system_chain(data)
                .ok()
                .flatten()?,
        );
        self.kept_stats.built_on_frame += 1;
        if self.keeps(key) {
            self.ready.insert(key, Arc::clone(&chain));
        }
        Some(chain)
    }

    /// Keep chains of the image scales `scales` only, from now on: every kept chain of another
    /// scale goes now. One being made is left to finish, and is not kept when it is done.
    pub fn keep_scales(&mut self, scales: &[u32]) {
        self.ready.retain(|k, _| scales.contains(&k.1));
        self.scales = Some(scales.to_vec());
    }

    /// Whether a chain made under `key` is kept: its scale is one [`Self::keep_scales`] named, or
    /// none was named.
    fn keeps(&self, key: ChainKey) -> bool {
        self.scales.as_ref().is_none_or(|s| s.contains(&key.1))
    }

    /// How many chains are kept at each image scale.
    #[must_use]
    pub fn kept_by_scale(&self) -> std::collections::BTreeMap<u32, usize> {
        let mut by = std::collections::BTreeMap::new();
        for k in self.ready.keys() {
            *by.entry(k.1).or_insert(0) += 1;
        }
        by
    }

    /// Whether a chain for `key` is kept.
    #[must_use]
    pub fn has_chain(&self, key: ChainKey) -> bool {
        self.ready.contains_key(&key)
    }

    /// What the server objects' chains have counted.
    #[must_use]
    pub fn kept_stats(&self) -> KeptChainStats {
        self.kept_stats
    }

    /// How many chains are kept, and their bytes, every level of each.
    #[must_use]
    pub fn kept_bytes(&self) -> (usize, usize) {
        let bytes = self
            .ready
            .values()
            .map(|c| c.levels.iter().map(Vec::len).sum::<usize>())
            .sum();
        (self.ready.len(), bytes)
    }
}

impl Default for MipWorker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
impl MipWorker {
    /// Wait for the worker to finish one chain, and take it in as [`Self::poll`] does.
    fn wait_one(&mut self) {
        let (key, chain) = self.done.recv().expect("the worker answers");
        self.in_flight.remove(&key);
        match chain {
            Some(c) if self.keeps(key) => {
                self.ready.insert(key, Arc::new(c));
            }
            Some(_) => {}
            None => {
                self.failed.insert(key);
            }
        }
    }
}

impl Drop for MipWorker {
    fn drop(&mut self) {
        // Closing the job channel ends the worker's loop.
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bc1(width: u32, height: u32, seed: u8) -> TextureData {
        let blocks = (width.div_ceil(4) * height.div_ceil(4)) as usize;
        #[allow(clippy::cast_possible_truncation)] // a deliberately wrapping byte pattern
        let level = (0..blocks * 8)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect();
        TextureData {
            width,
            height,
            format: TextureFormat::Bc1,
            levels: vec![level],
        }
    }

    fn key(n: u64) -> ChainKey {
        (n, 0)
    }

    /// A chain made here is the chain the upload would have made, and a texture that needs none
    /// is never queued.
    #[test]
    fn the_worker_builds_the_upload_s_own_chain() {
        let mut w = MipWorker::new();
        let data = bc1(128, 64, 7);
        assert!(matches!(w.prepare(key(1), &data), Prepared::Pending));
        assert_eq!(w.take_requested(), vec![key(1)]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let chain = loop {
            w.poll();
            if let Prepared::Ready(c) = w.prepare(key(1), &data) {
                break c;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the worker never finished"
            );
            std::thread::yield_now();
        };
        let direct = dereth_render::mip::compressed_system_chain(&data)
            .unwrap()
            .unwrap();
        assert_eq!(
            (chain.width, chain.height, chain.format),
            (direct.width, direct.height, direct.format)
        );
        assert_eq!(chain.levels, direct.levels);
        assert!(w.all_done(&[key(1)]));
        // The polling above asked again while it waited; those requests are spent.
        w.take_requested();

        let bgra = TextureData {
            width: 4,
            height: 4,
            format: TextureFormat::Bgra8,
            levels: vec![vec![0; 64]],
        };
        assert!(matches!(w.prepare(key(2), &bgra), Prepared::NotNeeded));
        assert!(w.take_requested().is_empty());
    }

    /// Below full texture detail the worker halves the picture to the image scale before it
    /// builds the chain, so the frame does neither: the chain is the one the upload would have
    /// built from the picture the frame would have halved, a quarter of the picture a side.
    #[test]
    fn the_worker_halves_a_picture_below_full_detail_as_the_frame_would() {
        let mut w = MipWorker::new();
        let data = bc1(256, 128, 3);
        let scaled_key = (5, ImageScale::QuarterRes as u32);
        assert!(matches!(
            w.prepare_scaled(scaled_key, &data, ImageScale::QuarterRes),
            Prepared::Pending
        ));
        w.wait_one();
        let Prepared::Ready(chain) = w.prepare_scaled(scaled_key, &data, ImageScale::QuarterRes)
        else {
            panic!("the worker finished the chain");
        };
        let halved = dereth_render::texture::scale_surface(&data, ImageScale::QuarterRes).unwrap();
        let direct = dereth_render::mip::compressed_system_chain(&halved)
            .unwrap()
            .unwrap();
        assert_eq!((chain.width, chain.height), (64, 32));
        assert_eq!(
            (chain.width, chain.height, chain.format),
            (direct.width, direct.height, direct.format)
        );
        assert_eq!(chain.levels, direct.levels);
    }

    /// **When the image scale changes, every kept chain of another scale goes, and one still
    /// being made at the old scale is made, counted as done, and not kept.** A chain made after
    /// the change at the new scale is kept. Without the drop the old chain stays; with the chain
    /// being made dropped too, the bake waiting on it would be told it is done before it is.
    #[test]
    fn a_scale_change_lets_the_old_scales_chains_go_and_one_being_made_goes_when_done() {
        let full = |n| (n, ImageScale::FullRes as u32);
        let quarter = |n| (n, ImageScale::QuarterRes as u32);
        let mut w = MipWorker::new();
        let data = bc1(64, 64, 9);
        w.offer(full(1), Arc::new(bc1(16, 16, 1)));
        w.offer(quarter(2), Arc::new(bc1(16, 16, 2)));
        assert!(matches!(w.prepare(full(3), &data), Prepared::Pending));
        w.keep_scales(&[ImageScale::QuarterRes as u32]);
        assert!(!w.has_chain(full(1)), "the old scale's chain goes");
        assert!(w.has_chain(quarter(2)), "the new scale's stays");
        assert!(
            !w.all_done(&[full(3)]),
            "the old scale's chain being made is still being made"
        );
        w.wait_one();
        assert!(w.all_done(&[full(3)]), "and done once it is");
        assert!(!w.has_chain(full(3)), "but not kept");
        w.offer(full(4), Arc::new(bc1(16, 16, 4)));
        w.offer(quarter(5), Arc::new(bc1(16, 16, 5)));
        assert_eq!(
            w.kept_by_scale(),
            [(ImageScale::QuarterRes as u32, 2)].into(),
            "only the new scale's chains are kept"
        );
    }
}
