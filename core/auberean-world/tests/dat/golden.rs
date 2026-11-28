//! Behaviour: none (a digest holding every block's scenery, grown through the scenery layer's generator, to what the rules grew before they moved there; the rules themselves are held by the tests beside it)

use std::collections::HashMap;

use auberean_primitives::DataId;
use auberean_world::place::PlaceRecords;
use auberean_world::scenery::{block_scenery, KeptClear, SceneryInput, SceneryObject};
use auberean_world::terrain::build_block;

use crate::common::{landblocks, need_world, World};

/// The FNV-1a hash of every block's scenery, the blocks in order, from before the generator
/// moved: each block's coordinates and objects, every number's bits.
const GROWN: u64 = 0x155E_7517_1AB0_0B89;
/// How many blocks, objects and frills it holds.
const COUNTS: (usize, usize, usize) = (65_024, 15_076_355, 14_715_834);

struct Fnv(u64);

impl Fnv {
    fn eat(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01B3);
        }
    }
    fn word(&mut self, v: u32) {
        self.eat(&v.to_le_bytes());
    }
    fn float(&mut self, v: f32) {
        self.word(v.to_bits());
    }
}

/// Block `(x, y)`'s scenery as the land grows it: clear of its placed objects, over its water.
fn grown(w: &World, x: i32, y: i32) -> Vec<SceneryObject> {
    let land = landblocks();
    let Some(lb) = land.get(&(x, y)) else {
        return Vec::new();
    };
    let (Some(scenes), terrain) = (w.region.scenes.as_ref(), &w.region.terrain) else {
        return Vec::new();
    };
    let Some(tb) = build_block(&w.region.land, w.region.surfaces(), land, x, y) else {
        return Vec::new();
    };
    let lookup = |id: u32| PlaceRecords::entity(&w.records, DataId(id));
    let obstacles = w.records.landblock_info(x, y).map_or_else(Vec::new, |i| {
        KeptClear::of_placed(&i.entities.entities, &lookup)
    });
    let water = w.region.water.as_ref().and_then(|ws| {
        let low = tb
            .geometry
            .vertices
            .iter()
            .map(|v| v.z)
            .fold(f32::INFINITY, f32::min);
        ws.block(&w.region.land, tb.x, tb.y, low).map(|b| b.height)
    });
    let input = SceneryInput {
        land: &w.region.land,
        terrain,
        scenes,
        vertices: &lb.vertices,
        block: &tb,
        obstacles: &obstacles,
        degrade: 1.0,
        water,
    };
    block_scenery(&input, &w.records)
}

/// Every block of the September 2013 world grows, through the scenery layer's generator, the
/// objects it grew before the generator moved there: the same objects, in the same order, at
/// the same places, turns and scales to the bit.
#[test]
fn every_blocks_scenery_is_what_it_grew_before_the_generator_moved() {
    let w = need_world!();
    let mut blocks: Vec<(i32, i32)> = landblocks().keys().copied().collect();
    blocks.sort_unstable();
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let per = blocks.len().div_ceil(threads).max(1);
    let mut digests: HashMap<(i32, i32), (u64, usize, usize)> = HashMap::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = blocks
            .chunks(per)
            .map(|chunk| {
                s.spawn(move || {
                    chunk
                        .iter()
                        .map(|&(x, y)| {
                            let objects = grown(w, x, y);
                            let mut h = Fnv(0xCBF2_9CE4_8422_2325);
                            for o in &objects {
                                h.word(o.object.0);
                                for v in [o.origin.x, o.origin.y, o.origin.z] {
                                    h.float(v);
                                }
                                for v in [o.rotation.w, o.rotation.x, o.rotation.y, o.rotation.z] {
                                    h.float(v);
                                }
                                for v in [o.scale.x, o.scale.y, o.scale.z] {
                                    h.float(v);
                                }
                                h.eat(&[u8::from(o.frill)]);
                            }
                            let frills = objects.iter().filter(|o| o.frill).count();
                            ((x, y), (h.0, objects.len(), frills))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for h in handles {
            digests.extend(h.join().expect("a block's scenery"));
        }
    });
    let mut all = Fnv(0xCBF2_9CE4_8422_2325);
    let (mut objects, mut frills) = (0usize, 0usize);
    for b in &blocks {
        let (h, n, f) = digests[b];
        #[allow(clippy::cast_sign_loss)]
        {
            all.word(b.0 as u32);
            all.word(b.1 as u32);
        }
        all.eat(&h.to_le_bytes());
        objects += n;
        frills += f;
    }
    let counts = (blocks.len(), objects, frills);
    eprintln!(
        "{} blocks, {objects} objects, {frills} frills: {:#018X}",
        blocks.len(),
        all.0
    );
    assert_eq!((all.0, counts), (GROWN, COUNTS));
}
