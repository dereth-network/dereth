//! What a person wrote into their own copy of an older release, taken along to the world that is
//! open: they say where the copy is, and which release it was made from when it doesn't say so.

use std::path::{Path, PathBuf};

use egui::{Label, RichText, Ui};
use lyceum_annals::own::MadeFrom;
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_window::Browse;

use crate::draw;
use crate::panel::{Now, Wish};
use crate::paths;

/// The page a person's older copy is named on.
#[derive(Debug, Default)]
pub(crate) struct Owned {
    copy: Option<PathBuf>,
    release: Option<PathBuf>,
    /// What the copy says itself of the release it was made from.
    says: Option<MadeFrom>,
    form: FormState,
}

/// The file of the world that `text` names, or its folder: as it is copied it has quotes around it.
fn world(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text.trim().trim_matches('"'));
    let inside = path.join("world.toml");
    match () {
        () if inside.is_file() => Ok(inside),
        () if path.is_file() && path.ends_with("world.toml") => Ok(path),
        () => Err("there's no world in that folder".to_owned()),
    }
}

/// The folder of the world whose file `path` is.
fn folder(path: Option<&PathBuf>) -> String {
    let folder = path.and_then(|p| p.parent());
    folder.map_or_else(String::new, |p| p.display().to_string())
}

impl Owned {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        let mut ui = draw::area(ui, ui.max_rect().shrink2(egui::vec2(PAD + 4.0, 10.0)));
        ui.spacing_mut().item_spacing.y = 6.0;
        let title = "Import from Older Copy";
        draw::say(&mut ui, title, theme::title(), look.text);
        let words = "Brings the changes you made in an older copy of the world into this one. If \
                     someone else changed the same values, you choose which to keep. Your older \
                     copy isn't modified.";
        let words = RichText::new(words).font(theme::text()).color(look.weak);
        ui.add(Label::new(words).wrap().selectable(false));
        ui.add_space(6.0);
        let open = now.world.annals.world.clone();
        let other = |text: &str| match world(text)? {
            path if same(&path, &open) => Err("that's the world you have open".to_owned()),
            path => Ok(path),
        };
        self.form.about("a copy of one's own");
        (self.form.names, self.form.from) = (170.0, 0.0);
        let copy = Field::new("copy", "Older copy")
            .hint("Path of its folder")
            .nothing("Folder path");
        let browse = |title: &str| Browse {
            title: title.to_owned(),
            folder: true,
            ..Browse::default()
        };
        let (is, what) = (folder(self.copy.as_ref()), browse("Older Copy"));
        let copy = paths::asked(&mut ui, now, &mut self.form, (copy, &is), what, other);
        if let Some(path) = copy.into_iter().next() {
            self.says = path.parent().and_then(MadeFrom::of);
            let here = self.says.as_ref().filter(|m| m.is_here());
            self.release = here.and_then(|m| m.world.clone());
            self.copy = Some(path);
        }
        let which = |m: &MadeFrom| match m.version.as_str() {
            "" => "an unknown release".to_owned(),
            version => format!("release {version}"),
        };
        match &self.says {
            Some(from) if from.is_here() => {
                draw::weak(&mut ui, format!("Based on {}.", which(from)));
            }
            says if self.copy.is_some() => {
                if let Some(from) = says {
                    let which = which(from);
                    let words = match from.world.as_ref() {
                        Some(at) => {
                            let place = folder(Some(at));
                            format!("Based on {which}, which is no longer in {place}.")
                        }
                        None => format!("Based on {which}."),
                    };
                    let words = RichText::new(words).font(theme::text()).color(look.ask.ink);
                    ui.add(Label::new(words).wrap().selectable(false));
                }
                let release = Field::new("release", "Original release")
                    .hint("Path of the unmodified release that your copy was made from")
                    .nothing("Folder path");
                let (is, what) = (folder(self.release.as_ref()), browse("Original Release"));
                let form = &mut self.form;
                let release = paths::asked(&mut ui, now, form, (release, &is), what, world);
                if let Some(path) = release.into_iter().next() {
                    self.release = Some(path);
                }
            }
            _ => {}
        }
        ui.add_space(6.0);
        let both = self.copy.clone().zip(self.release.clone());
        let find = ui.add_enabled(both.is_some(), egui::Button::new("Import Changes"));
        if let Some((copy, release)) = both.filter(|_| find.clicked()) {
            now.wish(Wish::Own { copy, release });
        }
    }
}

/// Whether two paths are of one file.
fn same(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_owned());
    real(a) == real(b)
}
