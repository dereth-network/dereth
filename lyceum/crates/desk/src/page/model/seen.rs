//! What a model looks like that isn't in the world yet.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_artwork::model_import::Collision;
use dereth_artwork::symbol::Kind;
use dereth_assets::{Decode as _, Setup};
use dereth_primitives::DataId;
use dereth_rules::appearance::LookFiles as _;
use lyceum_dats::{File, Month};
use lyceum_foundry::picture_import::Picture;
use lyceum_foundry::scene_import::Model;
use lyceum_looks::start::{self, Colors};
use lyceum_looks::{Body, ObjDesc};

use super::{worn_by, Wear};
use crate::art::{symbol, Names};
use crate::page::tried::{Seen, Trial};

/// What it is called for the picture.
const NAME: &str = "model-that-is-tried";

/// What it is worn on.
pub(super) struct Worn {
    pub wear: Wear,
    /// What the file of the look says now, and the look's number.
    pub text: Arc<str>,
    pub table: u32,
    /// The part each of its meshes is for, as far as that is said.
    pub parts: BTreeMap<String, u32>,
}

/// What is made of it.
#[derive(Debug)]
pub(super) struct Made {
    pub seen: Seen,
    /// With its mesh for the ground, when it gets one; and what is said of that.
    pub model: Arc<Model>,
    pub ground: Option<String>,
}

/// What is asked for.
pub(super) struct Asked {
    /// In the pack the look is in, when it is for one.
    pub trial: Trial,
    pub model: Arc<Model>,
    /// Where dyes color it.
    pub dyes: Option<Arc<Picture>>,
    pub collision: Collision,
    pub worn: Option<Worn>,
}

impl Asked {
    /// Makes it.
    ///
    /// # Errors
    /// Why the game can't have it, as a part of a sentence; nothing when that isn't known before
    /// each mesh has a part.
    pub fn make(&self) -> Result<Made, String> {
        let (model, ground) = self.on_ground();
        let seen = self.seen(&model)?;
        Ok(Made {
            seen,
            model,
            ground,
        })
    }

    /// The model with a mesh of all of it for the ground when what it is for is to have one, and what
    /// a person is told of that.
    fn on_ground(&self) -> (Arc<Model>, Option<String>) {
        let plain = || Arc::clone(&self.model);
        let lies = self
            .worn
            .as_ref()
            .and_then(|w| Some((w, w.wear.lies.as_ref()?)));
        let Some((worn, lies)) = lies.filter(|l| !l.0.parts.is_empty()) else {
            return (plain(), None);
        };
        let lies = match lies {
            Ok(lies) => lies,
            Err(why) => return (plain(), Some((*why).to_owned())),
        };
        let all = lies
            .worn
            .iter()
            .all(|n| worn.parts.values().any(|p| p == n));
        if lies.had && !all {
            let why = "Not changed. This model covers only some parts of the look.";
            return (plain(), Some(why.to_owned()));
        }
        match self.model.on_ground(&worn.parts, lies.rests) {
            Ok(model) => (Arc::new(model), Some("Made from this model.".to_owned())),
            Err(why) => (plain(), Some(format!("Can't be made: {why}."))),
        }
    }

    /// What is seen of `model`.
    fn seen(&self, model: &Model) -> Result<Seen, String> {
        let spread = match &self.worn {
            Some(worn) => {
                let names = Names::of(&self.trial.picture.view(), worn.wear.place.pack);
                let setup = names.called(super::look::BODY, worn.wear.setup);
                Some((setup, self.spread(worn).ok_or_else(String::new)?))
            }
            None => None,
        };
        let body = spread.as_ref().map(|(setup, parts)| (setup, parts));
        let (file, dye) = (format!("art/{NAME}.glb"), format!("art/{NAME}-dye.png"));
        let named = (NAME, NAME, &*file, self.dyes.as_ref().map(|_| &*dye));
        let row = model.row(named, self.collision, body);
        let mut files: BTreeMap<String, Arc<[u8]>> = BTreeMap::from([
            (format!("records/{NAME}.toml"), Arc::from(row.into_bytes())),
            (file, Arc::clone(&model.glb)),
        ]);
        if let Some(areas) = &self.dyes {
            files.insert(dye, Arc::from(areas.png()?));
        }
        let Some(worn) = &self.worn else {
            let (month, own) = self.trial.with(files)?;
            let setup = own.lock.get(Kind::Setup, &symbol(&self.trial.pack.0, NAME));
            return self.alone(&month, DataId(setup.ok_or("nothing is made of it")?));
        };
        // Those no part was said for aren't on the look.
        let names = Names::of(&self.trial.picture.view(), worn.wear.place.pack);
        let mut text = worn_by(&worn.text, &worn.wear, (NAME, model), &worn.parts, &names)?;
        if let Some(takes) = worn.wear.takes.as_ref().filter(|_| self.dyes.is_some()) {
            text = takes.with(&text, &worn.wear.name)?;
        }
        let path = worn.wear.place.path.clone();
        files.insert(path, Arc::from(text.into_bytes()));
        let given = self.trial.given(&self.trial.with(files)?.0)?;
        let colors = Colors {
            table: Some(worn.table),
            ..worn.wear.colors
        };
        let body = given.wardrobe.read(|f| start::colored(f, colors));
        Ok(Seen { given, body })
    }

    /// A part for every mesh: those no part was said for get some that nothing is for. They aren't
    /// seen in the picture. `None` when the body has too few.
    fn spread(&self, worn: &Worn) -> Option<BTreeMap<String, u32>> {
        let all = self
            .trial
            .given
            .wardrobe
            .read(|f| f.setup_parts(worn.wear.setup).len());
        let all = 0..u32::try_from(all).unwrap_or(0);
        let mut free = all.filter(|n| !worn.parts.values().any(|p| p == n));
        let mut out = worn.parts.clone();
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
        let person = self.trial.given.wardrobe.read(start::person);
        let person = person.and_then(|(body, looks)| Some((read(body)?, looks)));
        let both = read(setup).zip(person);
        let both = both.and_then(|(made, (body, looks))| {
            start::beside(made, self.model.size[0], &body, looks)
        });
        let (given, objdesc) = match both {
            Some((both, looks)) => (
                self.trial
                    .given(&month.with_record(setup, &both.encode()))?,
                looks,
            ),
            None => (self.trial.given(month)?, ObjDesc::default()),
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
}
