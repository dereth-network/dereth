//! A world's own land: one a world was given for itself, built on this computer over the last
//! retail data files, rather than the land those have.
//!
//! All the months of such a world are on it, and none of them has another. Without it nothing else
//! is shown for it, nor read: every height and every room would be another land's.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use dereth_dat::PairIterations;
use dereth_datfetch::files::land_folders;
use dereth_datfetch::Catalogue;
use dereth_pack::begun;
use dereth_pack::land::{self, BuiltLand, WorldLand};
use dereth_pack::store::DiskStore;

use crate::pair::Pair;
use crate::recipe::Makes;

/// The files every such land is built over, by the name the list of sets has for them.
const BASE: &str = "end-of-retail";

/// What a world says of a land of its own.
pub(crate) struct Own {
    asks: Result<WorldLand, String>,
    base: Option<PairIterations>,
    found: RwLock<Found>,
}

#[derive(Clone, Default)]
struct Found {
    /// The folder of the land.
    land: Option<PathBuf>,
    /// The files it is built over, with it laid over them.
    pair: Option<Arc<Pair>>,
}

/// The world file that says which land the world whose file is `world` is on, and what its first
/// month is played on: for one that begins in another world, that one's.
pub(crate) fn base(world: &Path) -> Option<PathBuf> {
    /// More worlds than begin in each other: a ring of them ends.
    const MOST: usize = 16;
    let mut world = world.to_owned();
    for _ in 0..MOST {
        let text = std::fs::read_to_string(&world).ok()?;
        let Some(from) = begun::start(&DiskStore, &world, &text) else {
            break;
        };
        world = from.world?;
    }
    Some(world)
}

/// What the world file `base` asks of a land of the world's own; nothing for one on retail's.
pub(crate) fn asks(base: &Path) -> Option<Result<WorldLand, String>> {
    land::is_own(base).then(|| {
        let asks = land::read(base);
        asks.and_then(|l| l.ok_or_else(|| "it doesn't say which land it is on".to_owned()))
    })
}

impl Own {
    pub fn new(asks: Result<WorldLand, String>, catalogue: &Catalogue) -> Self {
        let base = catalogue.set(BASE).and_then(|set| {
            Some(PairIterations {
                portal: set.iterations.portal?,
                cell: set.iterations.cell?,
                local: None,
            })
        });
        Self {
            asks,
            base,
            found: RwLock::default(),
        }
    }

    /// What the files of each of its months are made from: the files it is built over, and nothing
    /// else.
    pub fn makes(&self) -> Result<Makes, String> {
        let asks = self.asks.clone()?;
        let pair = self.base.ok_or("it's unknown which DAT files it is over")?;
        Ok(Makes {
            pair,
            recipe: None,
            digest: format!("land-{}", asks.recipe_hex()),
        })
    }

    fn found(&self) -> Found {
        let found = self.found.read().unwrap_or_else(PoisonError::into_inner);
        found.clone()
    }

    /// The files of its months, when they are here.
    pub fn pair(&self) -> Option<Arc<Pair>> {
        self.found().pair
    }

    /// Whether the land itself isn't here.
    pub fn lacks_land(&self) -> bool {
        self.asks.is_ok() && self.found().land.is_none()
    }

    /// Looks for the land in `folders`, and for the files it lies over among `pairs`: whether
    /// anything was found that wasn't before.
    pub fn look(&self, folders: &[PathBuf], pairs: &[Arc<Pair>]) -> bool {
        let (Ok(asks), before) = (&self.asks, self.found()) else {
            return false;
        };
        if before.pair.is_some() {
            return false;
        }
        let serves = |dir: &PathBuf| {
            let built = BuiltLand::read(dir).ok().flatten();
            built.is_some_and(|b| b.serves(asks))
        };
        let land = before.land.clone();
        let land = land.or_else(|| land_folders(folders).find(serves));
        let base = self.base.and_then(|base| {
            let mut pairs = pairs.iter();
            pairs.find(|p| p.iterations.serves(base))
        });
        let pair = land.as_ref().zip(base);
        let pair = pair.map(|(land, base)| Arc::new(base.under(land)));
        let more = land.is_some() && before.land.is_none() || pair.is_some();
        *self.found.write().unwrap_or_else(PoisonError::into_inner) = Found { land, pair };
        more
    }
}
