//! A picture of a person's own becomes a texture of the world: where it is from, what it is called,
//! and the size it gets; and where it is laid, when it is for a part of a look.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{vec2, ColorImage, Rect, TextureHandle, TextureOptions, Ui};
use lyceum_annals::brought::{Numbers, Says};
use lyceum_annals::{Act, What};
use lyceum_foundry::clothing_edit::Named;
use lyceum_foundry::picture_import::{Picture, LONGEST};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::Image;
use lyceum_window::Browse;

use super::look::{self, Lay, LINE};
use super::send::note;
use super::take::path;
use super::Page;
use crate::art::{New, Sort};
use crate::doer::Order;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::paths;

/// How wide the names of the fields are.
const NAMES: f32 = 100.0;

/// The side of the picture on the page.
const SIDE: f32 = 280.0;
/// The largest file that is read.
const LARGEST: u64 = 64 << 20;

/// What the files of pictures end in.
const END: &str = "png";

/// Whether the file at `path` may be a picture to bring in.
pub(crate) fn is_one(path: &Path) -> bool {
    let end = path.extension().and_then(|e| e.to_str());
    end.is_some_and(|e| e.eq_ignore_ascii_case(END))
}

/// The page of it.
pub(crate) struct Importing {
    pub file: Option<PathBuf>,
    /// The texture of a part of a look that it is laid instead of.
    pub lay: Option<Lay>,
    /// What the person calls it, once they said so.
    called: Option<String>,
    /// How often the file was to be read again.
    again: u32,
    read: Slot<(PathBuf, u32), Result<Arc<Picture>, String>>,
    shown: Option<(Arc<Picture>, TextureHandle)>,
    form: FormState,
}

impl std::fmt::Debug for Importing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Importing")
            .field("file", &self.file)
            .field("lay", &self.lay)
            .finish_non_exhaustive()
    }
}

/// The picture in the file at `path`.
fn read(path: &Path) -> Result<Arc<Picture>, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > LARGEST {
        return Err(format!("it is larger than {} MB", LARGEST >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Picture::read(&bytes).map(Arc::new)
}

/// What a picture is called by the name of its file.
pub(super) fn name_of(file: &Path) -> String {
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    draw::capital(stem.replace(['_', '-'], " ").trim())
}

impl Importing {
    pub fn new(file: Option<PathBuf>, lay: Option<Lay>) -> Self {
        Self {
            file,
            lay,
            called: None,
            again: 0,
            read: Slot::default(),
            shown: None,
            form: FormState::default(),
        }
    }

    /// Has the file read again: someone may have drawn on.
    pub fn ask_again(&mut self) {
        self.again += 1;
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, PAD));
        // Every line ends where the one the file is asked for in does.
        let inner = inner.with_max_x(inner.max.x.min(inner.min.x + paths::WIDEST));
        let mut page = draw::area(ui, inner);
        let ui = &mut page;
        ui.spacing_mut().item_spacing.y = 6.0;
        draw::title(ui, "Import Texture");
        if let Some(why) = look::why_not(now) {
            return note(ui, why);
        }
        note(
            ui,
            "Drop a PNG on this window, or browse for it. Dyes and color schemes don't change an \
             imported texture.",
        );
        if let Some(lay) = &self.lay {
            line(ui, "Apply To", &lay.called);
            if !lay.but.is_empty() {
                line(ui, "", &look::not_on(&lay.but));
            }
        }
        self.form.about("import a texture");
        (self.form.names, self.form.from) = (NAMES, 0.0);
        let was = self.file.as_deref().map(|f| f.display().to_string());
        let field = Field::new("file", "File").nothing("Path of a PNG");
        let png = Browse {
            title: "Import Texture".to_owned(),
            kind: "PNG picture".to_owned(),
            ends: vec!["png".to_owned()],
            ..Browse::default()
        };
        let is = was.as_deref().unwrap_or("");
        let asked = paths::asked(ui, now, &mut self.form, (field, is), png, path);
        if let Some(file) = asked.into_iter().next() {
            (self.file, self.called) = (Some(file), None);
        }
        let Some(file) = self.file.clone() else {
            return;
        };
        let key = (file.clone(), self.again);
        let from = file.clone();
        self.read.want(now.jobs, &key, move || read(&from));
        let picture = match self.read.get().filter(|_| self.read.has(&key)) {
            None => return drop(draw::weak(ui, "Reading the picture…")),
            Some(Err(why)) => {
                let words = format!("This file can't be used: {why}.");
                return drop(draw::say(ui, words, theme::text(), look.ask.ink));
            }
            Some(Ok(picture)) => Arc::clone(picture),
        };
        let name = self.called.clone().unwrap_or_else(|| name_of(&file));
        if let Some(name) = Field::new("called", "Name")
            .text(ui, &mut self.form, &name)
            .set
        {
            self.called = Some(name);
        }
        let ((w, h), (was_w, was_h)) = (picture.size, picture.was);
        line(ui, "Size", &format!("{was_w} × {was_h} pixels"));
        if picture.size != picture.was {
            let words = format!(
                "The sides of a texture are 1, 2, 4, 8 … {LONGEST} pixels, so it is imported at {w} × {h}."
            );
            line(ui, "", &words);
        }
        ui.add_space(4.0);
        let ready = !now.is_busy();
        let button = ui.horizontal(|ui| {
            ui.add_space(LINE);
            draw::main_button(ui, "Import", ready).clicked()
        });
        ui.add_space(8.0);
        self.draws(ui, &picture);
        if button.inner && ready {
            match act(now, &picture, &name, self.lay.as_ref()) {
                Ok(act) => {
                    now.order(Order::Do(act), self.lay.is_none());
                    match self.lay {
                        Some(_) => now.wish(Wish::Back),
                        None => {
                            (self.file, self.called) = (None, None);
                            now.wish(Wish::Open(Page::Art(Sort::Texture)));
                        }
                    }
                }
                Err(why) => now.wish(Wish::Warn(why)),
            }
        }
    }

    /// The picture as it will be, whole.
    fn draws(&mut self, ui: &mut Ui, picture: &Arc<Picture>) {
        if self
            .shown
            .as_ref()
            .is_none_or(|s| !Arc::ptr_eq(&s.0, picture))
        {
            let size = [picture.size.0 as usize, picture.size.1 as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, &picture.rgba);
            let texture = ui
                .ctx()
                .load_texture("a texture", image, TextureOptions::LINEAR);
            self.shown = Some((Arc::clone(picture), texture));
        }
        let Some((_, texture)) = &self.shown else {
            return;
        };
        let size = texture.size_vec2();
        let most = SIDE.min(ui.available_height()).max(1.0);
        let size = size * (most / size.max_elem());
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let whole = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        Image::of(texture.id(), whole).paint(ui.painter(), rect);
    }
}

/// A line that only says something.
pub(super) fn line(ui: &mut Ui, name: &str, words: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let from = ui.cursor().min.x;
        ui.add_space(LINE);
        draw::weak(ui, name);
        // Where the values of the fields begin.
        ui.add_space((from + NAMES + 2.0 * LINE - ui.cursor().min.x).max(0.0));
        draw::say(ui, words, theme::text(), Look::of(ui).text);
    });
}

/// What brings `picture` into the world, called `called`, and lays it where it is for.
fn act(now: &Now<'_>, picture: &Picture, called: &str, lay: Option<&Lay>) -> Result<Act, String> {
    let view = now.view();
    let store = now.world.store.get();
    let store = store.ok_or("Pictures can't be added while changes to this world aren't kept.")?;
    // For a look it goes where that is, so that each has the other.
    let (at, pack) = match lay {
        Some(lay) => (usize::from(lay.place.layer), Some(lay.place.pack)),
        None => (now.at, None),
    };
    let new = New::called(&view, (at, pack), called)?;
    let file = format!("art/{}.png", new.name);
    let sha256 = store.keep(&picture.png()?)?;
    let rows = picture.rows(&new.name, called.trim(), &file);
    let brings = |path: String, says: Says| What::File {
        path,
        was: None,
        now: Some(says),
        numbers: Numbers::new(),
    };
    let mut all = vec![
        brings(new.path, Says::Text(rows)),
        brings(file, Says::Bytes(sha256)),
    ];
    if let Some(lay) = lay {
        let text = look::laid(now, lay, &Named::Symbol(new.name))?;
        all.push(brings(lay.place.path.clone(), Says::Text(text)));
    }
    Ok(Act {
        month: now.world.annals.layers[at].id.clone(),
        pack: pack.map(|p| view.pack(p).name.clone()),
        title: format!("New texture: {}", called.trim()),
        what: What::Several(all),
        ..Act::default()
    })
}
