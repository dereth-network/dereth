//! A world opened to be worked in.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use lyceum_annals::brought::Store;
use lyceum_annals::repository::{home, Home};
use lyceum_annals::words::month;
use lyceum_annals::{Annals, Does, Row};

use crate::bring::Laid;

/// A world opened to be worked in: all it ever has, in every month.
#[derive(Debug)]
pub struct World {
    pub annals: Annals,
    /// What it is called.
    pub name: String,
    /// Its months, by their layers.
    pub months: Vec<Month>,
    /// What it says to whoever changes it.
    pub home: Home,
    /// Its own artwork and land, once they are read, and which land that was.
    artwork: Mutex<Option<(u64, Arc<Laid>)>>,
    /// What tells its land as it was last seen to be saved ([`Annals::land`]): another program
    /// changes it.
    land: AtomicU64,
    /// Where the pictures and models are kept that a person's changes add to it.
    pub(crate) store: OnceLock<Store>,
}

/// A month of the world, as the window names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Month {
    /// `February 2012`; the one the world starts with is `Launch`, or `Base`.
    pub name: String,
    /// The same in a few letters: `Feb 2012`.
    pub short: String,
    /// What the month is called: `Master of Arms`.
    pub title: String,
    pub year: u16,
    /// Its place in the year, from one.
    pub month: u8,
    /// How many things its own files say something of.
    pub changed: u32,
    /// Whether the world as it was then is on file.
    pub on_file: bool,
    /// Whether it says that it is finished.
    pub written: bool,
}

impl World {
    /// Takes `annals` to be worked in and makes what every look at them needs. It takes a moment on
    /// every core, so it is done where the window doesn't wait for it.
    #[must_use]
    pub fn new(annals: Annals) -> Self {
        let land = annals.land();
        let _ = annals.words();
        let _ = annals.refs();
        let _ = annals.habits();
        let home = home(&annals.world);
        let folder = annals.world.parent().and_then(|p| p.file_name());
        let name = match folder {
            _ if !home.title.is_empty() => home.title.clone(),
            Some(n) => n.to_string_lossy().into_owned(),
            None => "World".to_owned(),
        };
        let changed = changed(&annals);
        let dated = |date: &str| {
            let mut parts = date.split('-');
            let year: u16 = parts.next()?.parse().ok()?;
            Some((year, parts.next()?.parse::<u8>().ok()?))
        };
        let mut months: Vec<Month> = annals
            .layers
            .iter()
            .zip(changed)
            .map(|(l, changed)| {
                let (year, at) = dated(&l.date).unwrap_or_default();
                let name = month(l);
                let short = match name.rsplit_once(' ') {
                    Some((month, year)) if year.parse::<u16>().is_ok() => {
                        let few: String = month.chars().take(3).collect();
                        format!("{few} {year}")
                    }
                    _ => name.clone(),
                };
                Month {
                    name,
                    short,
                    title: l.title.clone(),
                    year,
                    month: at,
                    changed,
                    on_file: l.checkpoint,
                    written: l.written,
                }
            })
            .collect();
        // The world starts the month before its first patch.
        if let [start, first, ..] = &mut months[..] {
            (start.year, start.month) = match first.month {
                0 | 1 => (first.year.saturating_sub(1), 12),
                m => (first.year, m - 1),
            };
        }
        Self {
            home,
            annals,
            name,
            months,
            artwork: Mutex::default(),
            land: AtomicU64::new(land),
            store: OnceLock::new(),
        }
    }

    /// What tells its land as it was last seen to be saved.
    pub(crate) fn land(&self) -> u64 {
        self.land.load(Ordering::Acquire)
    }

    /// Its land was seen to be saved as `land` tells it.
    pub(crate) fn saw_land(&self, land: u64) {
        self.land.store(land, Ordering::Release);
    }

    /// What it brings of its own, as `read` reads it, unless that is known of the land as it is.
    pub(crate) fn artwork(&self, read: impl FnOnce() -> Laid) -> Arc<Laid> {
        let land = self.land();
        let mut known = self.artwork.lock().unwrap_or_else(PoisonError::into_inner);
        match &*known {
            Some((of, laid)) if *of == land => Arc::clone(laid),
            _ => {
                let laid = Arc::new(read());
                *known = Some((land, Arc::clone(&laid)));
                laid
            }
        }
    }

    /// The last month.
    #[must_use]
    pub fn last(&self) -> usize {
        self.months.len().saturating_sub(1)
    }
}

/// How many things the files of each layer say something of.
fn changed(annals: &Annals) -> Vec<u32> {
    let mut out = vec![0; annals.layers.len()];
    // The world on file at a checkpoint is no file of the month's.
    let own = |r: &&Row| r.layer == 0 || r.does != Does::Snapshot;
    for kind in (0..annals.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok()) {
        for item in annals.of_kind(kind) {
            let mut last = None;
            for r in annals.rows_of(*item).iter().filter(own) {
                if last.replace(r.layer) != Some(r.layer) {
                    out[usize::from(r.layer)] += 1;
                }
            }
        }
    }
    out
}
