//! What a page shows of artwork that isn't in the world yet: the files its import would write, over
//! those of a pack, and the month's with what they make, for the picture alone. What stops it there
//! would stop it in the game too, and is said in the same words.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use dereth_artwork::own::Own;
use dereth_pack::error::Error;
use lyceum_annals::brought::Borrows;
use lyceum_dats::{Month, Months};
use lyceum_looks::Body;

use crate::bring::Fault;
use crate::doer::Picture;
use crate::shape::Given;

/// It, drawn: the files with it, and what is seen of them.
#[derive(Debug)]
pub(super) struct Seen {
    pub given: Arc<Given>,
    pub body: Body,
}

/// A month it is tried in.
#[derive(Clone)]
pub(super) struct Trial {
    pub months: Arc<Months>,
    pub picture: Arc<Picture>,
    pub at: usize,
    /// The pack the files go to, and its folder.
    pub pack: (String, PathBuf),
    /// The month's files as they are without them.
    pub given: Arc<Given>,
}

impl Trial {
    /// The month with `files` in the pack, each by its path in it, and all the world brings then.
    ///
    /// # Errors
    /// Why the game can't have them, as a part of a sentence. What was wrong before is no reason:
    /// it is told elsewhere.
    pub fn with(&self, files: BTreeMap<String, Arc<[u8]>>) -> Result<(Month, Own), String> {
        self.with_lent(files, &Borrows::new())
    }

    /// The same, where what the files borrow is as `borrows` says.
    pub fn with_lent(
        &self,
        files: BTreeMap<String, Arc<[u8]>>,
        borrows: &Borrows,
    ) -> Result<(Month, Own), String> {
        let month = self.months.own(self.at)?.ok_or("the DAT files are gone")?;
        let update = &self.picture.world.annals.layers[self.at].id;
        let (pack, dir) = &self.pack;
        let ours: Vec<PathBuf> = files.keys().map(|path| dir.join(path)).collect();
        let wrong = |all: &[Error]| -> Vec<String> {
            let all = all.iter().map(Fault::of);
            let ours = all.filter(|f| ours.contains(&f.file));
            ours.map(|f| f.why).collect()
        };
        let laid = self.picture.own();
        let before = &laid.own;
        let mut own = before.clone();
        let bad = wrong(&own.put_over(update, (pack, dir), files));
        if let Some(why) = bad.into_iter().next() {
            return Err(why);
        }
        for (name, at) in borrows {
            own.lock.borrow_from(name, at.clone());
        }
        own.number_plain().map_err(|e| e.to_string())?;
        let lender = self.months.lender(&own, update);
        let (with, bad) = month.bringing(&own, update, &lender);
        let bad = wrong(&bad);
        if !bad.is_empty() {
            let lender = self.months.lender(before, update);
            let had = wrong(&month.bringing(before, update, &lender).1);
            if let Some(why) = bad.into_iter().find(|why| !had.contains(why)) {
                return Err(why);
            }
        }
        Ok((with, own))
    }

    /// The files of `month`, for a picture.
    pub fn given(&self, month: &Month) -> Result<Arc<Given>, String> {
        let wardrobe = self.given.wardrobe.over(Arc::new(month.store()?));
        Ok(Arc::new(Given::apart(wardrobe, false)))
    }
}
