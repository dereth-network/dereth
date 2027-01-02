//! What takes long to find out about a picture and hangs only on what its changes do: who names
//! what with them in, what they come to, what they make wrong, and the answer they are. Each is
//! made when it is first asked for, never by a part of a job ([`Jobs`](crate::job::Jobs)). A picture
//! that says something else of the same changes, a title or a reason, shares it with the one before.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use lyceum_annals::change::About;
use lyceum_annals::tell::Told;
use lyceum_annals::{Answer, Fault, Refs, Sum, View, Work};

use crate::art::Art;
use crate::bring::Laid;
use crate::doer::Picture;

#[derive(Debug, Default)]
pub(crate) struct Made {
    refs: OnceLock<Refs>,
    sum: OnceLock<Sum>,
    faults: OnceLock<Vec<Fault>>,
    answer: OnceLock<Answer>,
    art: OnceLock<Art>,
    /// By the land that is in it.
    own: Mutex<Option<(u64, Arc<Laid>)>>,
}

impl Made {
    pub fn own(&self, land: u64, make: impl FnOnce() -> Laid) -> Arc<Laid> {
        let mut own = self.own.lock().unwrap_or_else(PoisonError::into_inner);
        match &*own {
            Some((of, laid)) if *of == land => Arc::clone(laid),
            _ => {
                let laid = Arc::new(make());
                *own = Some((land, Arc::clone(&laid)));
                laid
            }
        }
    }

    pub fn art(&self, view: &View<'_>) -> &Art {
        self.art.get_or_init(|| Art::of(view))
    }
}

impl Picture {
    /// The next picture, after something was said of the changes that does nothing to the world:
    /// `work` does what these do.
    pub(crate) fn again(&self, work: &Work, about: &Arc<About>) -> Self {
        Self {
            world: Arc::clone(&self.world),
            work: work.clone(),
            about: Arc::clone(about),
            theirs: self.theirs.clone(),
            words: Arc::clone(&self.words),
            made: Arc::clone(&self.made),
            revision: self.revision + 1,
        }
    }

    /// Who names what, with the changes in.
    #[must_use]
    pub fn refs(&self) -> &Refs {
        let all = self.world.annals.refs();
        self.made.refs.get_or_init(|| all.with(&self.view()))
    }

    /// What the changes come to.
    #[must_use]
    pub fn sum(&self) -> &Sum {
        let sum = || Sum::of(&self.view(), &self.work);
        self.made.sum.get_or_init(sum)
    }

    /// What they make wrong.
    #[must_use]
    pub fn faults(&self) -> &[Fault] {
        self.made.faults.get_or_init(|| {
            let view = self.view();
            let items = view.draft.items();
            self.refs().check(&view, &self.words, &items).new
        })
    }

    /// The changes, to be told to others.
    #[must_use]
    pub fn told(&self) -> Told<'_> {
        let of = (&self.world.annals, &self.work);
        let (names, comes) = ((&*self.words, self.refs()), (self.sum(), self.faults()));
        Told::with(of, names, comes)
    }

    /// The answer to whoever sent the changes; none, when they are the person's own.
    pub(crate) fn answer(&self) -> Option<Answer> {
        let theirs = self.theirs.as_ref()?;
        let answer = self.made.answer.get_or_init(|| theirs.answer(&self.work));
        // What is said to all of it can be another since.
        Some(Answer {
            text: self.work.reply().to_owned(),
            ..answer.clone()
        })
    }
}
