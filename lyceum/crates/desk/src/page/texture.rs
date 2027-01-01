//! A picture of a person's own becomes a texture of the world: where it is from, what it is called,
//! and the size it gets; and where it is laid, when it is for a part of a look.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{vec2, ColorImage, Rect, ScrollArea, TextureHandle, TextureOptions, Ui};
use lyceum_annals::brought::{Borrows, Numbers, Says};
use lyceum_annals::tell::untitled;
use lyceum_annals::{Act, What};
use lyceum_foundry::clothing_edit::Named;
use lyceum_foundry::picture_import::{Picture, LONGEST};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::Image;
use lyceum_window::Browse;

use super::dye::{self, Areas};
use super::look::{self, Lay, LINE};
use super::model::halves;
use super::send::note;
use super::take::path;
use super::tried::{Seen, Trial};
use super::Page;
use crate::art::{New, Sort};
use crate::doer::Order;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::paths;
use crate::shape::Given;

mod seen;

use seen::Asked;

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

/// What a picture of a body with it is of: the file, how often it was read, where dyes color it, the
/// picture of the world, and the files.
type Key = (PathBuf, u32, Option<(PathBuf, u32)>, u64, u32);

/// The page of it.
pub(crate) struct Importing {
    pub file: Option<PathBuf>,
    /// The texture of a part of a look that it is laid instead of.
    pub lay: Option<Box<Lay>>,
    /// What the person calls it, once they said so.
    called: Option<String>,
    /// How often the file was to be read again.
    again: u32,
    read: Slot<(PathBuf, u32), Result<Arc<Picture>, String>>,
    dyes: Areas,
    /// It, and its dye areas.
    shown: [Option<(Arc<Picture>, TextureHandle)>; 2],
    asked: Option<(Key, Result<Asked, String>)>,
    seen: Slot<Key, Result<Arc<Seen>, String>>,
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

/// What is in the file at `path`.
pub(super) fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > LARGEST {
        return Err(format!("it is larger than {} MB", LARGEST >> 20));
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

/// The picture in the file at `path`.
fn read(path: &Path) -> Result<Arc<Picture>, String> {
    Picture::read(&bytes(path)?).map(Arc::new)
}

/// What a picture is called by the name of its file.
pub(super) fn name_of(file: &Path) -> String {
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    untitled(stem)
}

impl Importing {
    pub fn new(file: Option<PathBuf>, lay: Option<Box<Lay>>) -> Self {
        Self {
            file,
            lay,
            called: None,
            again: 0,
            read: Slot::default(),
            dyes: Areas::default(),
            shown: [None, None],
            asked: None,
            seen: Slot::default(),
            form: FormState::default(),
        }
    }

    /// Has the file read again: someone may have drawn on.
    pub fn ask_again(&mut self) {
        self.again += 1;
        self.dyes.ask_again();
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, PAD));
        let mut page = draw::area(ui, inner);
        let ui = &mut page;
        ui.spacing_mut().item_spacing.y = 6.0;
        draw::title(ui, "Import Texture");
        if let Some(why) = look::why_not(now) {
            return note(ui, why);
        }
        // What it is laid on is seen beside the fields, once its files are there.
        let given = self.lay.is_some() && now.files.are_given();
        let given = given.then(|| now.shapes.borrow_mut().given(now).ok().flatten());
        let Some(given) = given.flatten() else {
            // Every line ends where the one the file is asked for in does.
            let rest = ui.available_rect_before_wrap();
            let rest = rest.with_max_x(rest.max.x.min(rest.min.x + paths::WIDEST));
            return self.fields(&mut draw::area(ui, rest), now, None);
        };
        let (fields, picture) = halves(ui);
        let mut column = draw::area(ui, fields);
        ScrollArea::vertical()
            .id_salt("import texture")
            .auto_shrink(false)
            .show(&mut column, |ui| self.fields(ui, now, Some(&given)));
        let (Some(file), Some(Ok(_))) = (&self.file, self.read.get()) else {
            return;
        };
        let about = look::hash(&("texture", file));
        let seen = match self.seen.get() {
            Some(Err(_)) => return,
            Some(Ok(seen)) => Some(seen),
            None => None,
        };
        let given = seen.map(|s| Arc::clone(&s.given));
        let body = seen.map(|s| s.body.clone());
        let mut shapes = now.shapes.borrow_mut();
        shapes.on_page(ui, picture, (about, body), given, "Texture");
    }

    fn fields(&mut self, ui: &mut Ui, now: &Now<'_>, given: Option<&Arc<Given>>) {
        let look = Look::of(ui);
        note(ui, "Drop a PNG on this window, or browse for it.");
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
            self.dyes.file = None;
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
            note(ui, &words);
        }
        let dyes = match &self.lay {
            Some(lay) if dye::is_apart(given, &lay.colors) => {
                line(ui, "Dye Areas", dye::APART);
                None
            }
            Some(lay) if !lay.dyed => {
                line(ui, "Dye Areas", dye::NO_DYES);
                None
            }
            Some(lay) if lay.colors.scheme.is_none() && lay.takes.is_none() => {
                line(ui, "Dye Areas", dye::NO_COLORS);
                None
            }
            _ => match self.dyes.show(ui, now, &mut self.form, picture.size) {
                Ok(dyes) => dyes,
                Err(()) => return,
            },
        };
        let tried = match given {
            Some(given) => self.tries(now, given, &picture, dyes.as_ref()),
            None => Some(Ok(())),
        };
        if let Some(Err(why)) = &tried {
            let words = format!("This texture can't be used here: {why}.");
            ui.horizontal_wrapped(|ui| draw::say(ui, words, theme::text(), look.ask.ink));
        }
        ui.add_space(4.0);
        let ready = !now.is_busy() && matches!(tried, Some(Ok(())));
        let button = ui.horizontal(|ui| {
            ui.add_space(LINE);
            draw::main_button(ui, "Import", ready).clicked()
        });
        ui.add_space(8.0);
        self.draws(ui, &picture, dyes.as_ref());
        if button.inner && ready {
            match act(now, (&picture, dyes.as_deref()), &name, self.lay.as_deref()) {
                Ok(act) => {
                    now.order(Order::Do(act), self.lay.is_none());
                    match self.lay {
                        Some(_) => now.wish(Wish::Back),
                        None => {
                            (self.file, self.called) = (None, None);
                            self.dyes.file = None;
                            now.wish(Wish::Open(Page::Art(Sort::Texture)));
                        }
                    }
                }
                Err(why) => now.wish(Wish::Warn(why)),
            }
        }
    }

    /// Has the look it is for made with it, over the files `given`: whether that can be, once it is
    /// known.
    fn tries(
        &mut self,
        now: &Now<'_>,
        given: &Arc<Given>,
        picture: &Arc<Picture>,
        dyes: Option<&Arc<Picture>>,
    ) -> Option<Result<(), String>> {
        let (lay, file, months) = (
            self.lay.as_ref()?,
            self.file.as_ref()?,
            now.files.months(now)?,
        );
        let dyed = dyes.and(self.dyes.key());
        let key = (
            file.clone(),
            self.again,
            dyed,
            now.picture.revision,
            given.n,
        );
        if self.asked.as_ref().is_none_or(|a| a.0 != key) {
            let asked = look::laid(now, lay, &Named::Symbol(seen::NAME.to_owned()));
            let asked = asked.and_then(|mut text| {
                if let Some(takes) = lay.takes.as_ref().filter(|_| dyes.is_some()) {
                    text = takes.with(&text, &lay.name)?;
                }
                let own = now.picture.art().named(&lay.place, &lay.name);
                let id = own
                    .and_then(|o| o.id)
                    .ok_or("the look isn't there any more")?;
                let view = now.view();
                let pack = view.pack(lay.place.pack);
                Ok(Asked {
                    trial: Trial {
                        months: Arc::clone(&months),
                        picture: Arc::clone(now.picture),
                        at: now.at,
                        pack: (pack.name.clone(), pack.dir.clone()),
                        given: Arc::clone(given),
                    },
                    look: (lay.place.path.clone(), text, id),
                    colors: lay.colors,
                    texture: Arc::clone(picture),
                    dyes: dyes.cloned(),
                })
            });
            self.asked = Some((key.clone(), asked));
        }
        let asked = match &self.asked.as_ref()?.1 {
            Ok(asked) => asked.clone(),
            Err(why) => return Some(Err(why.trim_end_matches('.').to_owned())),
        };
        self.seen
            .want(now.jobs, &key, move || asked.make().map(Arc::new));
        let seen = self.seen.get().filter(|_| self.seen.has(&key))?;
        Some(seen.as_ref().map(drop).map_err(Clone::clone))
    }

    /// The picture as it will be, whole, and where dyes color it.
    fn draws(&mut self, ui: &mut Ui, picture: &Arc<Picture>, dyes: Option<&Arc<Picture>>) {
        let both = [Some(picture), dyes];
        let gap = ui.spacing().item_spacing.x;
        let wide = match dyes {
            Some(_) => (ui.available_width() - gap) / 2.0,
            None => ui.available_width(),
        };
        let most = SIDE.min(wide).max(1.0);
        ui.horizontal_top(|ui| {
            for (shown, picture) in self.shown.iter_mut().zip(both) {
                let Some(picture) = picture else {
                    *shown = None;
                    continue;
                };
                let (_, texture) = match shown.take().filter(|s| Arc::ptr_eq(&s.0, picture)) {
                    Some(same) => shown.insert(same),
                    None => {
                        let size = [picture.size.0 as usize, picture.size.1 as usize];
                        let image = ColorImage::from_rgba_unmultiplied(size, &picture.rgba);
                        let options = TextureOptions::LINEAR;
                        let texture = ui.ctx().load_texture("a texture", image, options);
                        shown.insert((Arc::clone(picture), texture))
                    }
                };
                let size = texture.size_vec2();
                let size = size * (most / size.max_elem());
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let whole = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
                Image::of(texture.id(), whole).paint(ui.painter(), rect);
            }
        });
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
        // As many lines as it needs.
        let words = egui::RichText::new(words)
            .font(theme::text())
            .color(Look::of(ui).text);
        ui.add(egui::Label::new(words).selectable(false).wrap());
    });
}

/// What brings `picture` into the world with its dye areas, called `called`, and lays it where it is
/// for.
fn act(
    now: &Now<'_>,
    (picture, dyes): (&Picture, Option<&Picture>),
    called: &str,
    lay: Option<&Lay>,
) -> Result<Act, String> {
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
    let dyes = match dyes {
        Some(areas) => Some((new.dyes(), store.keep(&areas.png()?)?)),
        None => None,
    };
    let dye = dyes.as_ref().map(|d| d.0.as_str());
    let is_dyed = dye.is_some();
    let rows = picture.rows(&new.name, called.trim(), (&file, dye));
    let brings = |path: String, says: Says| What::File {
        path,
        was: None,
        now: Some(says),
        numbers: Numbers::new(),
        borrowed: Borrows::new(),
    };
    let mut all = vec![
        brings(new.path, Says::Text(rows)),
        brings(file, Says::Bytes(sha256)),
    ];
    all.extend(dyes.map(|(file, sha256)| brings(file, Says::Bytes(sha256))));
    if let Some(lay) = lay {
        let mut text = look::laid(now, lay, &Named::Symbol(new.name))?;
        if let Some(takes) = lay.takes.as_ref().filter(|_| is_dyed) {
            text = takes.with(&text, &lay.name)?;
            all.extend(takes.sets(now, at));
        }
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
