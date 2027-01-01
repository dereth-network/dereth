//! What a part of a look is like with a texture that isn't in the world yet.

use std::collections::BTreeMap;
use std::sync::Arc;

use lyceum_foundry::picture_import::Picture;
use lyceum_looks::start::{self, Colors};

use crate::page::tried::{Seen, Trial};

/// What it is called for the picture.
pub(super) const NAME: &str = "texture-that-is-tried";

/// What is asked for.
#[derive(Clone)]
pub(super) struct Asked {
    /// In the pack the look is in.
    pub trial: Trial,
    /// The look: its file, what that says with the texture laid, and its number.
    pub look: (String, String, u32),
    pub colors: Colors,
    pub texture: Arc<Picture>,
    /// Where dyes color it.
    pub dyes: Option<Arc<Picture>>,
}

impl Asked {
    /// Makes it.
    ///
    /// # Errors
    /// Why the game can't have it, as a part of a sentence.
    pub fn make(&self) -> Result<Seen, String> {
        let (file, text, table) = &self.look;
        let (art, dye) = (format!("art/{NAME}.png"), format!("art/{NAME}-dye.png"));
        let named = (&*art, self.dyes.as_ref().map(|_| &*dye));
        let rows = self.texture.rows(NAME, NAME, named);
        let mut new: BTreeMap<String, Arc<[u8]>> = BTreeMap::from([
            (file.clone(), Arc::from(text.as_bytes())),
            (format!("records/{NAME}.toml"), Arc::from(rows.into_bytes())),
            (art, Arc::from(self.texture.png()?)),
        ]);
        if let Some(areas) = &self.dyes {
            new.insert(dye, Arc::from(areas.png()?));
        }
        let given = self.trial.given(&self.trial.with(new)?.0)?;
        let colors = Colors {
            table: Some(*table),
            ..self.colors
        };
        let body = given.wardrobe.read(|f| start::colored(f, colors));
        Ok(Seen { given, body })
    }
}
