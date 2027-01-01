//! A change someone sent, as it came: done over the world, all of it, whatever whoever keeps the
//! world says of it. What is told of the change is told of this, so that no word of theirs moves
//! what they are reading.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use lyceum_annals::answer::Sent;
use lyceum_annals::change::{About, Otherwise};
use lyceum_annals::shifts::{shifts, Shift};
use lyceum_annals::{parcel, Answer, Change, Outcome, Work};

use crate::doer::Picture;
use crate::page::reading::Reading;
use crate::shelf;
use crate::world::World;

/// A change someone sent.
#[derive(Debug)]
pub struct Theirs {
    /// The file it came in.
    pub file: PathBuf,
    /// Nobody sent it: it was made of the person's own copy of an older release.
    pub own: bool,
    /// The world with all of it in.
    pub base: Arc<Picture>,
    /// What comes out otherwise in this world than it did in the sender's.
    pub otherwise: Vec<Otherwise>,
    /// What came of it for its sender, and for whoever keeps the world when they took some of it in
    /// before; and what of that the world has by itself by now.
    pub came: Arc<Outcome>,
    /// What became of it each time it came before, the first first.
    pub earlier: Vec<Change>,
    reading: OnceLock<Arc<Reading>>,
}

/// What became, each time it came before, of the change that is `about` and whose file is at `file`
/// in the person's folder. It is what they have kept themselves.
fn earlier(file: &Path, about: &About) -> Vec<Change> {
    let mut own = file.ancestors().skip(1);
    let name = own.next().and_then(Path::file_name);
    let name = name.unwrap_or_default().to_string_lossy();
    let folder = own.nth(1);
    folder.map_or_else(Vec::new, |f| shelf::before(f, &name, about))
}

impl Theirs {
    /// The change in the file at `file`, done over `world`.
    ///
    /// # Errors
    /// What can't be read, or can't be done here, as a sentence.
    pub(crate) fn read(world: &Arc<World>, file: &Path) -> Result<Self, String> {
        let change = Change::read(&parcel::bytes(file)?)?.as_sent();
        let earlier = earlier(file, &change.about);
        let came = change.outcome(&world.annals);
        let came = earlier.iter().fold(came, |came, then| {
            came.after(&world.annals, then, &change.work)
        });
        let came = Arc::new(came);
        let over = change.over_all(&world.annals, &came)?;
        Ok(Self {
            file: file.to_owned(),
            own: lyceum_annals::pieces::is_own(file),
            base: Arc::new(Picture::of(
                world,
                &over.work,
                &Arc::new(change.about),
                None,
                0,
            )),
            otherwise: over.otherwise,
            came,
            earlier,
            reading: OnceLock::new(),
        })
    }

    /// What the change says of itself.
    #[must_use]
    pub fn about(&self) -> &About {
        &self.base.about
    }

    /// What there is to tell of it, made when it is first asked for.
    pub(crate) fn reading(&self) -> &Arc<Reading> {
        self.reading.get_or_init(|| Arc::new(Reading::of(self)))
    }

    /// What each change does in `now`, which came of it, that it didn't as it was sent, for what is
    /// decided of the others; by its number, in words.
    pub(crate) fn moved(&self, now: &Picture) -> BTreeMap<usize, String> {
        let (view, sent) = (now.view(), self.base.view());
        let all = shifts((&sent, &self.base.work), (&view, &now.work));
        let words = |s: &Shift| {
            let at = now
                .work
                .act(s.act)
                .and_then(|a| view.annals.layer(&a.month));
            let (now, sent) = ((&view, &*now.words), (&sent, &*self.base.words));
            (s.act, s.told(now, sent, at.unwrap_or(0)))
        };
        all.iter().map(words).collect()
    }

    /// The answer to it that `work`, which came of it, is.
    #[must_use]
    pub fn answer(&self, work: &Work) -> Answer {
        let base = &self.base;
        let view = base.view();
        let sent = Sent {
            about: self.about(),
            view: &view,
            words: &base.words,
            work: &base.work,
            sum: &self.reading().sum,
        };
        let world = &base.world;
        Answer::of(sent, &work.over(&world.annals), work, &world.home)
    }
}
