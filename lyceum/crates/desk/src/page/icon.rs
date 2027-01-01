//! A picture of a person's own becomes an icon of the world: where it is from and what it is called;
//! and what gets it, when it is for an item or for the colors of a look.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{pos2, vec2, ColorImage, CornerRadius, Rect, Sense, TextureHandle, TextureOptions, Ui};
use lyceum_annals::brought::{Borrows, Numbers, Place, Says};
use lyceum_annals::tell::count;
use lyceum_annals::{Act, ItemId, What};
use lyceum_foundry::clothing_edit::{self as edit, Named};
use lyceum_foundry::picture_import::{Picture, ICON as SIDE};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::Image;
use lyceum_window::Browse;

use super::look::{self, LINE};
use super::send::note;
use super::take::path;
use super::texture::{bytes, line, name_of};
use super::Page;
use crate::art::{New, Sort};
use crate::doer::Order;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::paths;

/// How wide the names of the fields are.
const NAMES: f32 = 100.0;
/// How many times as large it is seen beside its own size.
const LARGE: f32 = 4.0;

/// What an icon is for.
#[derive(Clone, Debug, PartialEq)]
pub enum IconFor {
    /// This field of a thing.
    Thing(ItemId, String),
    /// Items in some colors of a look.
    Look(Colored),
}

/// Some colors of a look of the world's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colored {
    pub place: Place,
    pub name: String,
    pub schemes: Vec<u32>,
    /// What a person calls the color, when it is one.
    pub called: String,
}

/// The page of it.
pub(crate) struct Importing {
    pub file: Option<PathBuf>,
    pub what: Option<IconFor>,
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
            .field("what", &self.what)
            .finish_non_exhaustive()
    }
}

/// The icon in the file at `path`.
fn read(path: &Path) -> Result<Arc<Picture>, String> {
    Picture::icon(&bytes(path)?).map(Arc::new)
}

impl Importing {
    pub fn new(file: Option<PathBuf>, what: Option<IconFor>) -> Self {
        Self {
            file,
            what,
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

    /// Whom it is for, as a person calls it; nothing when it is for nobody yet.
    ///
    /// # Errors
    /// That isn't there any more, as a sentence.
    fn whom(&self, now: &Now<'_>) -> Result<Option<String>, &'static str> {
        match &self.what {
            None => Ok(None),
            Some(IconFor::Thing(item, _)) => {
                let thing = now.look(*item).filter(|t| t.can_edit());
                let thing = thing.ok_or("What this icon was for can't be edited in this month.")?;
                Ok(Some(thing.title.clone()))
            }
            Some(IconFor::Look(of)) => {
                let own = now.picture.art().named(&of.place, &of.name);
                let own = own.ok_or("The look isn't there any more.")?;
                Ok(Some(match of.schemes.len() {
                    1 => format!("{}, {}", own.title, of.called),
                    n => format!("{}, {}", own.title, count(n, "color")),
                }))
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, PAD));
        // Every line ends where the one the file is asked for in does.
        let inner = inner.with_max_x(inner.max.x.min(inner.min.x + paths::WIDEST));
        let mut page = draw::area(ui, inner);
        let ui = &mut page;
        ui.spacing_mut().item_spacing.y = 6.0;
        draw::title(ui, "Import Icon");
        if let Some(why) = look::why_not(now) {
            return note(ui, why);
        }
        note(
            ui,
            "Drop a PNG on this window, or browse for it. White pixels take the color of a magic \
             item's outline.",
        );
        match self.whom(now) {
            Ok(Some(whom)) => line(ui, "Apply To", &whom),
            Ok(None) => {}
            Err(why) => return note(ui, why),
        }
        self.form.about("import an icon");
        (self.form.names, self.form.from) = (NAMES, 0.0);
        let was = self.file.as_deref().map(|f| f.display().to_string());
        let field = Field::new("file", "File").nothing("Path of a PNG");
        let png = Browse {
            title: "Import Icon".to_owned(),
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
                return drop(draw::say(ui, words, theme::text(), Look::of(ui).ask.ink));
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
        let (w, h) = picture.was;
        line(ui, "Size", &format!("{w} × {h} pixels"));
        if picture.size != picture.was {
            let words =
                format!("Icons are {SIDE} × {SIDE} pixels. This picture will be scaled to fit.");
            note(ui, &words);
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
            match act(now, &picture, &name, self.what.as_ref()) {
                Ok(act) => {
                    now.order(Order::Do(act), self.what.is_none());
                    match self.what {
                        Some(_) => now.wish(Wish::Back),
                        None => {
                            (self.file, self.called) = (None, None);
                            now.wish(Wish::Open(Page::Art(Sort::Icon)));
                        }
                    }
                }
                Err(why) => now.wish(Wish::Warn(why)),
            }
        }
    }

    /// The icon as it will be, large and in its own size.
    fn draws(&mut self, ui: &mut Ui, picture: &Arc<Picture>) {
        let same = self.shown.take().filter(|s| Arc::ptr_eq(&s.0, picture));
        let (_, texture) = self.shown.insert(same.unwrap_or_else(|| {
            let size = [picture.size.0 as usize, picture.size.1 as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, &picture.rgba);
            let options = TextureOptions::NEAREST;
            let texture = ui.ctx().load_texture("an icon", image, options);
            (Arc::clone(picture), texture)
        }));
        let ground = Look::of(ui).panel;
        ui.horizontal_top(|ui| {
            ui.add_space(LINE);
            for times in [LARGE, 1.0] {
                let (rect, _) = ui.allocate_exact_size(texture.size_vec2() * times, Sense::hover());
                let round = CornerRadius::same(theme::ROUND);
                ui.painter().rect_filled(rect, round, ground);
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                Image::of(texture.id(), whole).paint(ui.painter(), rect);
            }
        });
    }
}

/// What brings `picture` into the world as an icon called `called`, and gives it to what it is for.
fn act(
    now: &Now<'_>,
    picture: &Picture,
    called: &str,
    what: Option<&IconFor>,
) -> Result<Act, String> {
    let view = now.view();
    let store = now.world.store.get();
    let store = store.ok_or("Icons can't be added while changes to this world aren't kept.")?;
    // For a look it goes where that is, so that each has the other.
    let (at, pack) = match what {
        Some(IconFor::Look(of)) => (usize::from(of.place.layer), Some(of.place.pack)),
        _ => (now.at, None),
    };
    let new = New::called(&view, (at, pack), called)?;
    let file = format!("art/{}.png", new.name);
    let sha256 = store.keep(&picture.png()?)?;
    let row = Picture::icon_row(&new.name, called.trim(), &file);
    let brings = |path: String, says: Says, numbers: Numbers| What::File {
        path,
        was: None,
        now: Some(says),
        numbers,
        borrowed: Borrows::new(),
    };
    let mut numbers = Numbers::new();
    let mut more = Vec::new();
    match what {
        Some(IconFor::Thing(item, field)) => {
            let thing = now.look(*item).ok_or("It isn't there any more.")?;
            let (id, its) = new.number(&view, at, Sort::Icon)?;
            numbers = its;
            let turn = now.picture.turn(&thing, field, Some(i64::from(id).into()));
            let (item, fields) = (thing.own.clone(), turn.into_iter().collect());
            more.push(What::Set { item, fields });
        }
        Some(IconFor::Look(of)) => {
            let own = now.picture.art().named(&of.place, &of.name);
            let own = own.ok_or("The look isn't there any more.")?;
            let icon = Named::Symbol(new.name.clone());
            let text = edit::set_icon(Some(&own.text), &own.name, &of.schemes, Some(&icon))?;
            let text = text.ok_or("The look isn't there any more.")?;
            let path = of.place.path.clone();
            more.push(brings(path, Says::Text(text), Numbers::new()));
        }
        None => {}
    }
    let mut all = vec![
        brings(new.path, Says::Text(row), numbers),
        brings(file, Says::Bytes(sha256), Numbers::new()),
    ];
    all.extend(more);
    Ok(Act {
        month: now.world.annals.layers[at].id.clone(),
        pack: pack.map(|p| view.pack(p).name.clone()),
        title: format!("New icon: {}", called.trim()),
        what: What::Several(all),
        ..Act::default()
    })
}
