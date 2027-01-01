//! What a look is chosen from, and what is drawn of one: the clothing tables that dress a setup, the
//! colors of a table's schemes, and a setup dressed in a description.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use dereth_animation::data::AnimAssets as _;
use dereth_animation::parts::ObjDesc;
use dereth_assets::motion::ClothingTable;
use dereth_assets::Decode;
use dereth_dat::{DbType, RetailDatStore};
use dereth_primitives::DataId;
use dereth_rules::appearance::{self, LookFiles};
use dereth_world_data::anim_assets::DatAnimAssets;
use lyceum_foundry::dresser::{Answer, Dresser, Missing, Question};
use lyceum_foundry::looks::{plain, DatFiles};

/// What a preview draws: a setup dressed in a description, at a size.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// The setup; or, for a small picture, a model that is a part of one.
    pub setup: DataId,
    pub objdesc: ObjDesc,
    pub scale: f32,
    /// The motion table it moves by: its own, else its setup's.
    pub motions: Option<DataId>,
}

/// The colors color scheme `key` of clothing table `table` gives at `shade`: one for each of its
/// palette changes, `[r, g, b]`. A range holds a ramp from dark to light, of which the cloth
/// mostly shows the lighter part, so each is the mean of the lighter half of its ranges' colors.
#[must_use]
pub fn scheme_colors(files: &DatFiles, table: u32, key: u32, shade: f64) -> Vec<[u8; 3]> {
    let Some(t) = files.clothing(table) else {
        return Vec::new();
    };
    let Some(scheme) = t.palette_templates.get(&key) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for effect in &scheme.subpalette_effects {
        let id = appearance::palette_at(&files.palette_set(effect.palette_set.0), shade);
        let Some(colors) = files.palette(id) else {
            continue;
        };
        let rgb = |c: u32| [(c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF];
        // The ranges count a later palette's 2,048 entries; a palette of the files from before
        // Throne of Destiny holds 256, each eight of those.
        let unit = if colors.len() <= 256 { 8 } else { 1 };
        let mut all: Vec<[u32; 3]> = Vec::new();
        for r in &effect.ranges {
            let from = usize::try_from(r.offset / unit).unwrap_or(usize::MAX);
            let to = from.saturating_add(usize::try_from(r.length / unit).unwrap_or(0));
            all.extend(
                colors
                    .get(from..to.min(colors.len()))
                    .unwrap_or(&[])
                    .iter()
                    .map(|c| rgb(*c)),
            );
        }
        if all.is_empty() {
            continue;
        }
        all.sort_by_key(|[r, g, b]| r * 3 + g * 6 + b);
        let light = &all[all.len() / 2..];
        let n = u32::try_from(light.len()).unwrap_or(1).max(1);
        let mut sum = [0u32; 3];
        for c in light {
            for (s, v) in sum.iter_mut().zip(c) {
                *s += v;
            }
        }
        out.push(sum.map(|v| u8::try_from(v / n).unwrap_or(u8::MAX)));
    }
    out
}

/// Which clothing tables dress each setup: every clothing table of the files, read once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClothingIndex {
    pub by_setup: BTreeMap<u32, Vec<u32>>,
}

impl ClothingIndex {
    /// The index of `store`'s clothing tables.
    #[must_use]
    pub fn read(store: &RetailDatStore) -> Self {
        let mut by_setup: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for id in store.ids_of(DbType::Clothing) {
            let Some(t) = store
                .read_typed(DbType::Clothing, id)
                .ok()
                .and_then(|b| ClothingTable::decode_payload_in(store.era_of(id), id, &b).ok())
            else {
                continue;
            };
            for setup in t.clothing_bases.keys() {
                by_setup.entry(setup.0).or_default().push(id.0);
            }
        }
        Self { by_setup }
    }

    /// The clothing tables that dress `setup`, in id order.
    #[must_use]
    pub fn dressing(&self, setup: u32) -> &[u32] {
        self.by_setup.get(&setup).map_or(&[], Vec::as_slice)
    }
}

/// What the data files have to dress a look with, and who knows what a creature wears, for threads
/// that share it. It reads files and waits for answers: nothing that a window waits for asks it
/// anything.
pub struct Wardrobe {
    dresser: Arc<Dresser>,
    store: Arc<RetailDatStore>,
    files: Mutex<DatFiles>,
    setups: DatAnimAssets,
    clothing: OnceLock<ClothingIndex>,
}

impl std::fmt::Debug for Wardrobe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wardrobe").finish_non_exhaustive()
    }
}

/// How finely shades are told apart: a shade is written with two digits after the point.
const SHADES: u32 = 100;

impl Wardrobe {
    #[must_use]
    pub fn new(store: Arc<RetailDatStore>, dresser: Arc<Dresser>) -> Self {
        Self {
            dresser,
            files: Mutex::new(DatFiles::new(Arc::clone(&store))),
            setups: DatAnimAssets::new(Arc::clone(&store)),
            clothing: OnceLock::new(),
            store,
        }
    }

    /// One of other files, which asks the same tools what a creature wears.
    #[must_use]
    pub fn over(&self, store: Arc<RetailDatStore>) -> Self {
        Self::new(store, Arc::clone(&self.dresser))
    }

    /// The files it reads.
    #[must_use]
    pub fn store(&self) -> &Arc<RetailDatStore> {
        &self.store
    }

    fn files(&self) -> MutexGuard<'_, DatFiles> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What `f` finds in the files. Everybody else waits until it has.
    pub fn read<T>(&self, f: impl FnOnce(&DatFiles) -> T) -> T {
        f(&self.files())
    }

    /// What the server's tools make of `of`; `None` without them.
    fn answer(&self, of: &Question) -> Option<Arc<Answer>> {
        // Nobody waits for the files while this waits for the answer.
        let records = self.files().records().clone();
        self.dresser.wait("wardrobe", of, &records)
    }

    fn description(&self, of: &Question) -> ObjDesc {
        match self.answer(of) {
            Some(is) => is.description.clone(),
            None => plain(&of.look, &*self.files()),
        }
    }

    /// Why a creature is drawn without what it wears; `None` while it isn't.
    #[must_use]
    pub fn missing(&self) -> Option<Missing> {
        self.dresser.missing()
    }

    /// The look `of` a thing with what it wields, at the size `scale`, which moves by the table
    /// `motions`, or by its setup's own; `None` for one without a setup.
    #[must_use]
    pub fn body(&self, of: &Question, scale: f32, motions: Option<u32>) -> Option<Body> {
        let setup = DataId(of.look.setup.filter(|s| *s != 0)?);
        let motions = motions.filter(|m| *m != 0).map(DataId);
        Some(Body {
            setup,
            objdesc: self.description(of),
            scale,
            motions: motions.or_else(|| self.setups.setup(setup)?.default_motion_table),
        })
    }

    /// The colors the own clothing of the look `of` has, as [`scheme_colors`] has them.
    #[must_use]
    pub fn colors(&self, of: &Question) -> Vec<[u8; 3]> {
        let Some(table) = of.look.clothing_base else {
            return Vec::new();
        };
        let own = || u32::try_from(of.look.palette_template?).ok();
        let scheme = match self.answer(of) {
            Some(is) => is.scheme,
            None => own(),
        };
        let Some(scheme) = scheme else {
            return Vec::new();
        };
        let shade = of.look.shade.unwrap_or(0.0);
        scheme_colors(&self.files(), table, scheme, shade)
    }

    /// The setups there are.
    #[must_use]
    pub fn setups(&self) -> Vec<u32> {
        let all = self.store.ids_of(DbType::Setup);
        all.into_iter().map(DataId::raw).collect()
    }

    /// Whether there is a record `id`.
    #[must_use]
    pub fn has(&self, id: u32) -> bool {
        self.store.portal_file().contains(DataId(id))
    }

    /// The clothing tables that dress `setup`. The first time, every one there is is read.
    #[must_use]
    pub fn dressing(&self, setup: u32) -> &[u32] {
        let all = self
            .clothing
            .get_or_init(|| ClothingIndex::read(&self.store));
        all.dressing(setup)
    }

    /// The color schemes of the clothing table `table`.
    #[must_use]
    pub fn schemes(&self, table: u32) -> Vec<u32> {
        let table = self.files().clothing(table);
        table.map_or_else(Vec::new, |t| t.palette_templates.keys().copied().collect())
    }

    /// The shades the look `of` is another at: of each the first and the last.
    #[must_use]
    pub fn shades(&self, of: &Question) -> Vec<(f64, f64)> {
        let mut of = of.clone();
        let mut out: Vec<(f64, f64)> = Vec::new();
        let mut last = None;
        for n in 0..=SHADES {
            let shade = f64::from(n) / f64::from(SHADES);
            of.look.shade = Some(shade);
            let is = self.description(&of);
            match out.last_mut() {
                Some(run) if last.as_ref() == Some(&is) => run.1 = shade,
                _ => out.push((shade, shade)),
            }
            last = Some(is);
        }
        out
    }
}

/// A key naming a picture of `setup` dressed in `od`, the same from one run to the next.
#[must_use]
pub fn look_key(setup: DataId, od: &ObjDesc) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    let mut eat = |v: u32| {
        for b in v.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
    };
    eat(setup.0);
    eat(od.palette_id.0);
    for p in &od.part_changes {
        eat(p.part_index);
        eat(p.part_id.0);
    }
    for t in &od.texture_changes {
        eat(t.part_index);
        eat(t.old_texture.0);
        eat(t.new_texture.0);
    }
    for s in &od.subpalettes {
        eat(s.palette_set.0);
        eat(s.offset);
        eat(s.length);
    }
    h
}
