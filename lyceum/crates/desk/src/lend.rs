//! The months a look can be borrowed from: those of the world this one begins in, also the later
//! ones, or its own when it begins in none. They are read the first time somebody wants to borrow,
//! and their files are others than those of the month that is worked in.

use std::sync::Arc;

use lyceum_annals::change::About;
use lyceum_annals::{Far, Work};
use lyceum_dats::{Months, Places};

use crate::desk::Others;
use crate::doer::Picture;
use crate::files::{lack, Said};
use crate::job::Slot;
use crate::panel::Now;
use crate::shape::Given;
use crate::world::World;

/// The world with those months, as it is saved, and their files.
#[derive(Debug)]
pub(crate) struct Lent {
    pub picture: Picture,
    pub months: Arc<Months>,
}

/// How that world is read.
#[derive(Clone)]
struct Ways {
    others: Others,
    places: Places,
}

/// That world, once it is read, and the files of the month of it that is looked at.
#[derive(Default)]
pub(crate) struct Lending {
    ways: Option<Ways>,
    far: Arc<Far>,
    /// The month of it that was chosen last.
    pub at: Option<usize>,
    world: Slot<(), Result<Arc<Lent>, String>>,
    given: Slot<usize, Result<Arc<Given>, String>>,
}

impl std::fmt::Debug for Lending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lending")
            .field("world", &self.world)
            .finish_non_exhaustive()
    }
}

impl Lent {
    fn read(
        ways: &Ways,
        far: &Far,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let world = &ways.places.base;
        let annals = (ways.others)(world, far)?;
        let layers: Vec<_> = annals.layers.iter().map(|l| l.files.clone()).collect();
        let months = Months::new(&layers, ways.places.of(world), wake);
        let (world, about) = (Arc::new(World::new(annals)), Arc::<About>::default());
        Ok(Self {
            picture: Picture::of(&world, &Work::default(), &about, None, 0),
            months: Arc::new(months),
        })
    }

    /// What a person calls the month at `at`.
    pub fn month(&self, at: usize) -> &str {
        let months = &self.picture.world.months;
        months.get(at).map_or("", |m| m.name.as_str())
    }
}

impl Lending {
    /// Those that are read by `others`, with files that are had as from `places`.
    pub fn new(places: Option<Places>, others: Others) -> Self {
        let ways = places.map(|places| Ways { others, places });
        Self {
            ways,
            ..Self::default()
        }
    }

    /// The world with those months; nothing while it is read.
    ///
    /// # Errors
    /// Why it can't be, as a part of a sentence.
    pub fn world(&mut self, now: &Now<'_>) -> Result<Option<Arc<Lent>>, String> {
        let Some(ways) = self.ways.clone() else {
            return Err("there are no DAT files".to_owned());
        };
        let (far, waker) = (Arc::clone(&self.far), now.jobs.waker().clone());
        self.world.want(now.jobs, &(), move || {
            Lent::read(&ways, &far, move || waker.wake()).map(Arc::new)
        });
        if self.world.is_broken(&()) {
            return Err("unexpected error".to_owned());
        }
        self.world.get().cloned().transpose()
    }

    /// Whether files of those months are being made, or got.
    pub fn is_busy(&self) -> bool {
        let lent = self.world.get().and_then(|w| w.as_ref().ok());
        lent.is_some_and(|l| l.months.is_busy())
    }

    /// How many of its files were read, and how many there are.
    pub fn far(&self) -> (usize, usize) {
        self.far.files()
    }

    /// The files of the month of `lent` at `at`; nothing while they are opened. Who wears what is
    /// known by `own`, a month of this world's.
    ///
    /// # Errors
    /// Why there are none, and what can be done about it.
    pub fn given(
        &mut self,
        now: &Now<'_>,
        (lent, at): (&Lent, usize),
        own: &Arc<Given>,
    ) -> Result<Option<Arc<Given>>, Said> {
        let month = lent.month(at);
        if !lent.months.is_wanted(at) {
            lent.months.want(&[at]);
        }
        if let Some(said) = lack(&lent.months, at, month) {
            return Err(said);
        }
        let (months, own) = (Arc::clone(&lent.months), Arc::clone(own));
        self.given.want(now.jobs, &at, move || {
            let month = months.own(at)?.ok_or("they are gone")?;
            let wardrobe = own.wardrobe.over(Arc::new(month.store()?));
            Ok(Arc::new(Given::apart(wardrobe, true)))
        });
        let couldnt = |why: &str| Said {
            words: format!("Couldn't read {month}'s DAT files: {why}"),
            act: None,
        };
        if self.given.is_broken(&at) {
            return Err(couldnt("they don't open"));
        }
        match self.given.get().filter(|_| self.given.has(&at)) {
            Some(Ok(given)) => Ok(Some(Arc::clone(given))),
            Some(Err(why)) => Err(couldnt(why)),
            None => Ok(None),
        }
    }
}
