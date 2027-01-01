//! The months a look can be borrowed from: those of the world this one begins in, also the later
//! ones, or its own when it begins in none. They are read the first time somebody wants to borrow,
//! and their files are others than those of the month that is worked in.

use std::sync::Arc;

use lyceum_annals::change::About;
use lyceum_annals::{Far, Work};
use lyceum_dats::{Months, Places};
use lyceum_foundry::months::{Getting, Step};

use crate::desk::{Gets, Others};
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
    /// How often it was read: what was known of another is known of this no more.
    pub turn: u32,
}

/// How that world is read.
#[derive(Clone)]
struct Ways {
    others: Others,
    places: Places,
    gets: Option<Gets>,
}

/// That world, once it is read, and the files of the month of it that is looked at.
#[derive(Default)]
pub(crate) struct Lending {
    ways: Option<Ways>,
    far: Arc<Far>,
    /// The month of it that was chosen last.
    pub at: Option<usize>,
    world: Slot<u32, Result<Arc<Lent>, String>>,
    turn: u32,
    /// What its later months need, while somebody waits for it: it is there once the world is read
    /// again.
    getting: Option<Arc<Getting>>,
    got: Slot<u32, Result<(), String>>,
    /// How often it was asked for, and why it didn't come the last time.
    asked: u32,
    pub couldnt: Option<String>,
    given: Slot<usize, Result<Arc<Given>, String>>,
}

impl std::fmt::Debug for Lending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lending")
            .field("world", &self.world)
            .finish_non_exhaustive()
    }
}

impl Drop for Lending {
    /// Nobody waits for it any more.
    fn drop(&mut self) {
        if let Some(getting) = &self.getting {
            getting.stop();
        }
    }
}

impl Lent {
    fn read(
        ways: &Ways,
        (turn, far): (u32, &Far),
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
            turn,
        })
    }

    /// What a person calls the month at `at`.
    pub fn month(&self, at: usize) -> &str {
        let months = &self.picture.world.months;
        months.get(at).map_or("", |m| m.name.as_str())
    }
}

impl Lending {
    /// Those that are read by `others`, with files that are had as from `places`, and what is got by
    /// `gets`.
    pub fn new(places: Option<Places>, others: Others, gets: Option<Gets>) -> Self {
        let ways = places.map(|places| Ways {
            others,
            places,
            gets,
        });
        let mut out = Self::default();
        out.ways = ways;
        out
    }

    /// The world with those months; nothing while it is read.
    ///
    /// # Errors
    /// Why it can't be, as a part of a sentence.
    pub fn world(&mut self, now: &Now<'_>) -> Result<Option<Arc<Lent>>, String> {
        let Some(ways) = self.ways.clone() else {
            return Err("there are no DAT files".to_owned());
        };
        self.comes(now, &ways);
        let (far, waker) = (Arc::clone(&self.far), now.jobs.waker().clone());
        let turn = self.turn;
        self.world.want(now.jobs, &turn, move || {
            Lent::read(&ways, (turn, &far), move || waker.wake()).map(Arc::new)
        });
        if self.world.is_broken(&turn) {
            return Err("unexpected error".to_owned());
        }
        self.world.get().cloned().transpose()
    }

    /// Whether what the later months of that world need can be got.
    pub fn can_get(&self) -> bool {
        self.ways.as_ref().is_some_and(|w| w.gets.is_some())
    }

    /// What is got for them, as far as it is.
    pub fn getting(&self) -> Option<&Getting> {
        self.getting.as_deref()
    }

    /// Gets what they need, unless somebody waits for it already.
    pub fn get(&mut self) {
        if self.getting.is_none() {
            (self.getting, self.couldnt) = (Some(Arc::default()), None);
            self.asked += 1;
        }
    }

    /// Takes in what was got: the world is read again with it.
    fn comes(&mut self, now: &Now<'_>, ways: &Ways) {
        let (Some(getting), Some(gets)) = (self.getting.clone(), ways.gets.clone()) else {
            return;
        };
        if getting.step() == Step::Here {
            if self.world.has(&self.turn) || self.world.is_broken(&self.turn) {
                self.getting = None;
            }
            return;
        }
        let (world, tells) = (ways.places.base.clone(), Arc::clone(&getting));
        let asked = self.asked;
        (self.got).want(now.jobs, &asked, move || gets(&world, &tells));
        let got = self.got.get().filter(|_| self.got.has(&asked));
        match got {
            Some(Ok(())) => {
                getting.tell(Step::Here);
                self.turn += 1;
                self.far = Arc::default();
            }
            Some(Err(why)) => {
                self.couldnt = (!getting.is_stopped()).then(|| why.clone());
                self.getting = None;
            }
            None if self.got.is_broken(&asked) => {
                self.couldnt = Some("unexpected error".to_owned());
                self.getting = None;
            }
            None => {}
        }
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
