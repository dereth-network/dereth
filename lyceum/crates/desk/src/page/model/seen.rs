//! What a model looks like that isn't in the world yet: made of the rows its import would write, over
//! the month's files, for the picture alone. What stops it there would stop it in the game too, and
//! is said in the same words.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use dereth_artwork::model_import::{node_model, Collision};
use dereth_artwork::own::PackFiles;
use dereth_artwork::symbol::Kind;
use dereth_assets::{Decode as _, Setup};
use dereth_primitives::DataId;
use dereth_rules::appearance::LookFiles as _;
use lyceum_dats::{File, Month, Months};
use lyceum_foundry::scene_import::Model;
use lyceum_looks::start;
use lyceum_looks::{Body, ObjDesc};

use super::Wear;
use crate::bring::Fault;
use crate::doer::Picture;
use crate::shape::Given;

/// The pack it is in for the picture, which no world has one of, and what it is called there.
const PACK: &str = "model-that-is-tried";
const NAME: &str = "model";
const FILE: &str = "art/model.glb";

/// The numbers of the files such pictures are of, which are no month's.
static NEXT: AtomicU32 = AtomicU32::new(1 << 31);

/// It, drawn: the files with it, and what is seen of them.
#[derive(Debug)]
pub(super) struct Seen {
    pub given: Arc<Given>,
    pub body: Body,
}

/// What is asked for.
pub(super) struct Asked {
    pub months: Arc<Months>,
    pub picture: Arc<Picture>,
    pub at: usize,
    pub model: Arc<Model>,
    pub collision: Collision,
    /// What it is worn on, with the look's number, and the part each of its meshes is for, as far as
    /// that is said.
    pub worn: Option<(Wear, u32, BTreeMap<String, u32>)>,
    /// The month's files as they are without it.
    pub given: Arc<Given>,
}

impl Asked {
    /// Makes it.
    ///
    /// # Errors
    /// Why the game can't have it, as a part of a sentence; nothing when that isn't known before
    /// each mesh has a part.
    pub fn make(&self) -> Result<Seen, String> {
        let month = self.months.own(self.at)?.ok_or("the DAT files are gone")?;
        let update = &self.picture.world.annals.layers[self.at].id;
        let spread = match &self.worn {
            Some(worn) => Some((worn.0.setup, self.spread(worn).ok_or_else(String::new)?)),
            None => None,
        };
        let body = spread.as_ref().map(|(setup, parts)| (*setup, parts));
        let row = self.model.row((NAME, NAME, FILE), self.collision, body);
        let files = BTreeMap::from([
            (format!("records/{NAME}.toml"), Arc::from(row.into_bytes())),
            (FILE.to_owned(), Arc::clone(&self.model.glb)),
        ]);
        let mut own = self.picture.own().own.clone();
        let files = PackFiles::new(Path::new(PACK), files);
        if let Some(e) = own.put_what_reads(update, PACK, files).first() {
            return Err(Fault::of(e).why);
        }
        own.number_plain().map_err(|e| e.to_string())?;
        let id = |kind, name: &str| own.lock.get(kind, &format!("{PACK}:{name}"));
        let lender = self.months.lender(&own, update);
        let (month, wrong) = month.bringing(&own, update, &lender);
        let mut wrong = wrong.iter().map(Fault::of);
        if let Some(fault) = wrong.find(|f| f.file.starts_with(PACK)) {
            return Err(fault.why);
        }
        let none = || "nothing is made of it".to_owned();
        let Some((wear, table, parts)) = &self.worn else {
            let setup = DataId(id(Kind::Setup, NAME).ok_or_else(none)?);
            return self.alone(&month, setup);
        };
        let put = parts.iter().map(|(node, part)| {
            let model = id(Kind::GfxObj, &node_model(NAME, node)?);
            Ok((*part, model.ok_or_else(none)?))
        });
        let put = put.collect::<Result<Vec<_>, String>>()?;
        let given = self.files(&month)?;
        let colors = start::Colors {
            table: Some(*table),
            ..wear.colors
        };
        let body = given.wardrobe.read(|f| start::wearing(f, colors, &put));
        Ok(Seen { given, body })
    }

    /// A part for every mesh: those no part was said for get some that nothing is for. They aren't
    /// seen in the picture. `None` when the body has too few.
    fn spread(
        &self,
        (wear, _, parts): &(Wear, u32, BTreeMap<String, u32>),
    ) -> Option<BTreeMap<String, u32>> {
        let all = self
            .given
            .wardrobe
            .read(|f| f.setup_parts(wear.setup).len());
        let all = 0..u32::try_from(all).unwrap_or(0);
        let mut free = all.filter(|n| !parts.values().any(|p| p == n));
        let mut out = parts.clone();
        for node in &self.model.nodes {
            if !out.contains_key(node) {
                out.insert(node.clone(), free.next()?);
            }
        }
        Some(out)
    }

    /// The thing `setup` of `month` with a person beside it, who shows how large it is.
    fn alone(&self, month: &Month, setup: DataId) -> Result<Seen, String> {
        let read = |id: DataId| {
            let bytes = month.read(File::Portal, id)?;
            Setup::decode_payload_in(month.era(), id, &bytes).ok()
        };
        let person = self.given.wardrobe.read(start::person);
        let person = person.and_then(|(body, looks)| Some((read(body)?, looks)));
        let both = read(setup).zip(person);
        let both = both.and_then(|(made, (body, looks))| {
            start::beside(made, self.model.size[0], &body, looks)
        });
        let (given, objdesc) = match both {
            Some((both, looks)) => (
                self.files(&month.with_record(setup, &both.encode()))?,
                looks,
            ),
            None => (self.files(month)?, ObjDesc::default()),
        };
        Ok(Seen {
            given,
            body: Body {
                setup,
                objdesc,
                scale: 1.0,
                motions: None,
            },
        })
    }

    /// The files of `month`, for a picture.
    fn files(&self, month: &Month) -> Result<Arc<Given>, String> {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let wardrobe = self.given.wardrobe.over(Arc::new(month.store()?));
        Ok(Arc::new(Given { n, wardrobe }))
    }
}
