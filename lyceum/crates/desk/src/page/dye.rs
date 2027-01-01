//! Where dyes color a texture of a person's own: a second picture, white there.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::Ui;
use lyceum_foundry::picture_import::Picture;
use lyceum_looks::start::{self, Colors};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look};
use lyceum_window::Browse;

use super::take::path;
use super::texture::{bytes, line};
use crate::draw;
use crate::job::Slot;
use crate::panel::Now;
use crate::paths;
use crate::shape::Given;

/// What is asked of a file: which, how often it was to be read, and the size it gets.
type Key = (PathBuf, u32, (u32, u32));

/// What stands there when nobody can choose a color.
pub(super) const NO_COLORS: &str = "This look has no colors to take the dyes from.";

/// What stands there when no dye colors the model under the texture.
pub(super) const NO_DYES: &str = "This model can't be dyed. Import a model with dye areas instead.";

/// What stands there when what wears the look has a palette of its own under it: the colors of the
/// look are colors of that one, and what is imported has another.
pub(super) const APART: &str = "The colors of this look don't change imported artwork.";

/// Whether that is so of what is seen in `colors`. A person's body wears what is in the palette
/// everything worn has.
pub(super) fn is_apart(given: Option<&Arc<Given>>, colors: &Colors) -> bool {
    let person = |g: &Arc<Given>| g.wardrobe.read(|f| start::skin(f, colors.setup).is_some());
    colors.under.is_some_and(|p| p != start::WORN) && given.is_some_and(|g| !person(g))
}

/// The file that says it, when there is one.
#[derive(Debug, Default)]
pub(super) struct Areas {
    pub file: Option<PathBuf>,
    /// How often the file was to be read again.
    again: u32,
    read: Slot<Key, Result<Arc<Picture>, String>>,
}

/// The dye areas in the file at `path`, for a texture of the size `size`.
fn read(path: &Path, size: (u32, u32)) -> Result<Arc<Picture>, String> {
    Picture::dye_areas(&bytes(path)?, size).map(Arc::new)
}

impl Areas {
    /// Has the file read again: someone may have drawn on.
    pub fn ask_again(&mut self) {
        self.again += 1;
    }

    /// Which file, and how often it was to be read.
    pub fn key(&self) -> Option<(PathBuf, u32)> {
        Some((self.file.clone()?, self.again))
    }

    /// The line it is asked for in, and what is in the file, for a texture of the size `size`.
    ///
    /// # Errors
    /// That isn't known yet, or the file is none; the page says which.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        form: &mut FormState,
        size: (u32, u32),
    ) -> Result<Option<Arc<Picture>>, ()> {
        let was = self.file.as_deref().map(|f| f.display().to_string());
        let field = Field::new("dyes", "Dye Areas").nothing("Path of a PNG (optional)");
        let png = Browse {
            title: "Dye Areas".to_owned(),
            kind: "PNG picture".to_owned(),
            ends: vec!["png".to_owned()],
            ..Browse::default()
        };
        let one = |text: &str| match text.trim().is_empty() {
            true => Ok(None),
            false => path(text).map(Some),
        };
        let is = was.as_deref().unwrap_or("");
        let asked = paths::asked(ui, now, form, (field, is), png, one);
        if let Some(file) = asked.into_iter().next() {
            self.file = file;
        }
        line(ui, "", "White where a dye changes the color.");
        let Some(file) = self.file.clone() else {
            return Ok(None);
        };
        let key = (file.clone(), self.again, size);
        self.read.want(now.jobs, &key, move || read(&file, size));
        match self.read.get().filter(|_| self.read.has(&key)) {
            None => {
                draw::weak(ui, "Reading the picture…");
                Err(())
            }
            Some(Err(why)) => {
                let words = format!("This file can't be used: {why}.");
                draw::say(ui, words, theme::text(), Look::of(ui).ask.ink);
                Err(())
            }
            Some(Ok(picture)) => Ok(Some(Arc::clone(picture))),
        }
    }
}
