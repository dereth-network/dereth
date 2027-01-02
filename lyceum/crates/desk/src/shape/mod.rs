//! What a thing looks like in the world: its body as the game draws it, at the top of its form, and
//! pictures of it with another model, clothing, color or shade to choose from.
//!
//! All of it is drawn of the data files of the month that is worked in and of no other: a month that
//! hasn't its own yet is said so. The drawing is done by a thread that has a device of its own; the
//! window asks for a picture and shows the last one until it is there. Nothing is drawn, nor asked
//! for, while nothing is another than it was.

pub(crate) mod choose;
pub(crate) mod pane;
mod rows;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use lyceum_annals::ItemId;
use lyceum_dats::Months;
use lyceum_foundry::dresser::{Dresser, Missing};
use lyceum_looks::artist::Files as Drawn;
use lyceum_looks::{look_key, Artist, Ask, Body, ObjDesc, Picture, Small, Wardrobe};
use lyceum_widgets::Image;

use self::pane::Pane;
pub(crate) use self::rows::worn;
pub(crate) use self::rows::Rows;
use crate::files::{here, lack, Act, Files, Here, Said};
use crate::job::{Jobs, Slot};
use crate::panel::Now;
use crate::thing::Thing;

/// The fields that say how a thing looks, and that are chosen by how it would look.
pub(crate) const MODEL: &str = "did.Setup";
pub(crate) const CLOTHING: &str = "did.ClothingBase";
pub(crate) const COLOR: &str = "int.PaletteTemplate";
pub(crate) const SHADE: &str = "float.Shade";

/// The commands that choose them, and what else a person may call each.
pub(crate) const COMMANDS: [(&str, &str, &str); 4] = [
    (MODEL, "Change Model…", "setup look appearance picture"),
    (
        CLOTHING,
        "Change Clothing…",
        "clothing base look appearance picture",
    ),
    (
        COLOR,
        "Change Color…",
        "palette template dye look appearance picture",
    ),
    (
        SHADE,
        "Change Shade…",
        "color light dark look appearance picture",
    ),
];

/// Whether the field `field` is chosen by how the thing looks with it.
pub(crate) fn is_shape(field: &str) -> bool {
    [MODEL, CLOTHING, COLOR, SHADE].contains(&field)
}

/// How many small pictures are kept: more than a sheet shows of them, whatever the window's size.
const KEPT: usize = 320;
/// The side of one in a line, twice as fine as a point.
const IN_LINE: u32 = 40;

/// The data files of a month, read for what things look like.
pub(crate) struct Given {
    /// Their number among those that were read.
    pub n: u32,
    pub wardrobe: Wardrobe,
    /// They are of a month that something is borrowed from, and of none of the world's.
    pub lent: bool,
}

/// The numbers of files that are no month's as they are begin here.
static APART: AtomicU32 = AtomicU32::new(1 << 31);

impl std::fmt::Debug for Given {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Given").field(&self.n).finish()
    }
}

impl Given {
    /// Those that `wardrobe` reads, which are no month of the world's as it is; `lent`, when
    /// something is borrowed from them.
    pub fn apart(wardrobe: Wardrobe, lent: bool) -> Self {
        let n = APART.fetch_add(1, Ordering::Relaxed);
        Self { n, wardrobe, lent }
    }

    fn drawn(&self) -> Drawn {
        (self.n, Arc::clone(self.wardrobe.store()))
    }

    pub fn body(&self, r: &Rows) -> Option<Body> {
        self.wardrobe.body(&r.of, r.scale, r.motions)
    }
}

/// A thing in a picture of the world, in a month, and the files it is looked at with.
type Of = (ItemId, u64, usize, u32);

/// What a thing looks like.
#[derive(Debug)]
struct Shape {
    /// Its number among those that were worked out.
    n: u64,
    given: Arc<Given>,
    rows: Rows,
    /// Nothing for a thing without a model.
    body: Option<Body>,
    colors: Vec<[u8; 3]>,
    /// Why it is drawn without what it wears.
    lacks: Option<Missing>,
}

/// A small picture that was drawn, and the frame it was last seen in.
struct Held {
    texture: Option<TextureHandle>,
    seen: u64,
}

/// The looks of the window's things. Nobody reads any files for them until one is looked at.
#[derive(Default)]
pub(crate) struct Shapes {
    /// Who knows what a creature wears.
    dresser: Arc<Dresser>,
    /// There is a graphics card to draw with.
    draws: bool,
    /// Something is looked at in this frame.
    looked: bool,
    /// The last frame in which a page had the picture, and the files that was of, once it has any.
    paged: Option<(u64, Option<Arc<Given>>)>,
    /// The month that is worked in has no files to see the thing with.
    lacks: bool,
    /// The thing has no model: what it looked like with one is seen nowhere.
    bare: bool,
    frame: u64,
    /// The month whose files were asked for.
    works: Option<usize>,
    given: Slot<(Here, u64), Result<Arc<Given>, String>>,
    read: u32,
    asked: Option<Of>,
    shape: Slot<Of, Arc<Shape>>,
    worked: u64,
    /// The colors that are seen in a line, and what they look like there.
    swatch: Option<(Vec<[u8; 3]>, TextureHandle)>,
    artist: Option<Artist>,
    pane: Pane,
    held: HashMap<u64, Held>,
    wanted: Vec<Small>,
}

impl std::fmt::Debug for Shapes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shapes")
            .field("asked", &self.asked)
            .field("shape", &self.shape)
            .field("artist", &self.artist)
            .finish_non_exhaustive()
    }
}

fn image(p: &Picture) -> ColorImage {
    let size = p.size.map(|s| s as usize);
    ColorImage::from_rgba_unmultiplied(size, &p.rgba)
}

impl Shapes {
    pub fn new(dresser: Arc<Dresser>) -> Self {
        Self {
            dresser,
            ..Self::default()
        }
    }

    /// A frame begins on a device that `draws` or doesn't: what was drawn since the last is taken in.
    pub fn begin(&mut self, ctx: &Context, draws: bool) {
        (self.frame, self.looked, self.draws) = (self.frame + 1, false, draws);
        let Some(artist) = &mut self.artist else {
            return;
        };
        let (seen, drawn) = artist.take();
        if let Some(seen) = seen {
            self.pane.takes(ctx, seen);
        }
        for d in drawn {
            let texture = d.picture.map(|p| {
                let name = format!("look {:016X}", d.key);
                ctx.load_texture(name, image(&p), TextureOptions::LINEAR)
            });
            let seen = self.frame;
            self.held.insert(d.key, Held { texture, seen });
        }
    }

    /// The frame is laid out: what was looked at and isn't there is drawn.
    pub fn end(&mut self, jobs: &Jobs) {
        if !self.looked {
            self.asked = None;
            self.pane.is_away();
        }
        if self.paged.as_ref().is_some_and(|p| p.0 + 1 == self.frame) {
            // The page has no picture any more, so the form shows its own in the next frame.
            jobs.waker().wake();
        }
        let mut wanted = std::mem::take(&mut self.wanted);
        let page = self.paged.as_ref().filter(|p| p.0 == self.frame);
        let given = page.and_then(|p| p.1.as_ref());
        let own = self.shape.get().map(|s| &s.given);
        // Pages have small pictures also while nothing is selected.
        let own = own.or_else(|| self.given.get()?.as_ref().ok());
        if given.is_some_and(|g| g.lent) {
            // What else is seen beside what another month lends is of the world's own.
            let files = own.map(|g| g.drawn());
            for small in &mut wanted {
                small.files = small.files.take().or_else(|| files.clone());
            }
        }
        let given = given.or(own);
        if let Some(files) = given.map(|g| g.drawn()) {
            let view = self.pane.wants().filter(|_| self.draws);
            if self.artist.is_some() || view.is_some() || !wanted.is_empty() {
                let artist = self.artist.get_or_insert_with(|| {
                    let waker = jobs.waker().clone();
                    Artist::new(Arc::new(move || waker.wake()))
                });
                artist.look_at(&files, view);
                artist.pictures(&files, wanted);
            }
        }
        if self.held.len() > KEPT {
            let mut seen: Vec<u64> = self.held.values().map(|h| h.seen).collect();
            seen.sort_unstable();
            let last = seen[seen.len() - KEPT];
            let now = self.frame;
            self.held.retain(|_, h| h.seen >= last.min(now));
        }
    }

    /// Has the body at the top of the form do something.
    pub fn moves(&mut self, ask: Ask) {
        self.pane.asks(ask);
    }

    /// Whether something that is looked at isn't there yet. A body that moves is.
    pub fn is_busy(&self, files: &Files) -> bool {
        if !self.looked {
            return false;
        }
        let behind = files.there().is_none_or(|months| {
            let at = self.works.unwrap_or(0);
            let own = lack(&months, at, "").is_none();
            let key = (here(&months, at), files.laid());
            own && !self.given.has(&key) && !self.given.is_broken(&key)
        });
        let shape = |of: &Of| !self.shape.has(of) && !self.shape.is_broken(of);
        let draws = self.artist.as_ref().is_some_and(Artist::is_busy);
        behind || self.asked.as_ref().is_some_and(shape) || (draws && !self.pane.moves())
    }

    /// The window's device is another, and has none of the pictures.
    pub fn renew(&mut self) {
        self.held.clear();
        self.swatch = None;
        self.shape = Slot::default();
        self.pane = Pane::default();
        self.artist = None;
    }

    /// The files of the month that is worked in, or why there are none; nothing while they are
    /// opened.
    pub fn given(&mut self, now: &Now<'_>) -> Result<Option<Arc<Given>>, Said> {
        self.files(now)
    }

    /// Whether a page has the picture there is of what is looked at: there is one, and it is seen
    /// once.
    fn is_on_page(&self) -> bool {
        let last = self.paged.as_ref();
        last.is_some_and(|p| p.0 + 1 >= self.frame)
    }

    /// Draws the body `of` a page in `rect` of it, from the files `given`. The number with it tells
    /// it from others.
    pub fn on_page(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        (about, body): (u64, Option<Body>),
        given: Option<Arc<Given>>,
        title: &str,
    ) {
        self.looked = true;
        self.pane.comes_to(about);
        let opens = given.is_none();
        self.paged = Some((self.frame, given));
        self.pane.draws(ui, rect, (body.as_ref(), opens), title);
    }

    fn files(&mut self, now: &Now<'_>) -> Result<Option<Arc<Given>>, Said> {
        self.looked = true;
        let Some(months) = now.files.months(now) else {
            return Ok(None);
        };
        self.follow(now.jobs, &months, (now.at, now.files.lay(now)));
        let month = now.month(now.at);
        if let Some(said) = lack(&months, now.at, month) {
            return Err(said);
        }
        let key = (here(&months, now.at), now.files.lay(now));
        if self.given.is_broken(&key) {
            return Err(couldnt(month, "it doesn't open"));
        }
        // Until what was changed is laid over the files they are shown as they were.
        let same = self.given.key().is_some_and(|k| k.0 .0 == now.at);
        match self.given.get().filter(|_| same) {
            Some(Ok(given)) => Ok(Some(Arc::clone(given))),
            Some(Err(why)) => Err(couldnt(month, why)),
            None => Ok(None),
        }
    }

    /// Goes to the files of the month that is worked in, which are made when they can be.
    fn follow(&mut self, jobs: &Jobs, months: &Arc<Months>, (at, laid): (usize, u64)) {
        if self.works.replace(at) != Some(at) {
            months.want(&crate::files::with_last(at));
        }
        if lack(months, at, "").is_some() {
            return;
        }
        let (months, n) = (Arc::clone(months), self.read + 1);
        let key = (here(&months, at), laid);
        let dresser = Arc::clone(&self.dresser);
        let new = self.given.want(jobs, &key, move || {
            let month = months.own(at)?.ok_or("they are gone")?;
            let wardrobe = Wardrobe::new(Arc::new(month.store()?), dresser);
            Ok(Arc::new(Given {
                n,
                wardrobe,
                lent: false,
            }))
        });
        self.read += u32::from(new);
    }

    /// What `thing` looks like; nothing while that is worked out, and the last there was of it when
    /// only something of it is another.
    fn shape(&mut self, now: &Now<'_>, thing: &Thing) -> Result<Option<Arc<Shape>>, Said> {
        if let Some(given) = self.files(now)? {
            let of = (thing.item, now.picture.revision, now.at, given.n);
            self.asked = Some(of);
            let (picture, state) = (Arc::clone(now.picture), thing.state.clone());
            let (kind, at, n) = (thing.kind, thing.month, self.worked + 1);
            let new = self.shape.want(now.jobs, &of, move || {
                let rows = Rows::read(&picture.view(), (kind, &state), at);
                let (body, colors) = (given.body(&rows), given.wardrobe.colors(&rows.of));
                let lacks = given.wardrobe.missing();
                Arc::new(Shape {
                    lacks: lacks.filter(|_| rows.of.look.is_creature()),
                    n,
                    given,
                    rows,
                    body,
                    colors,
                })
            });
            self.worked += u64::from(new);
        }
        let there = self.shape.key().filter(|k| k.0 == thing.item);
        Ok(there.and_then(|_| self.shape.get().cloned()))
    }

    /// The small picture `key`, `side` pixels high and wide, of what `of` says; the default one
    /// while it is drawn.
    pub fn small(
        &mut self,
        key: (u64, u32),
        of: impl Fn() -> Option<Body> + Send + Sync + 'static,
    ) -> Option<Image> {
        self.small_of(key, None, of)
    }

    /// The same, drawn from the files `given` when it says some.
    pub fn small_of(
        &mut self,
        (key, side): (u64, u32),
        given: Option<&Given>,
        of: impl Fn() -> Option<Body> + Send + Sync + 'static,
    ) -> Option<Image> {
        if let Some(held) = self.held.get_mut(&key) {
            held.seen = self.frame;
            return held.texture.as_ref().map(|t| Image::from(t.id()));
        }
        if self.draws && !self.wanted.iter().any(|s| s.key == key) {
            let of = Arc::new(of);
            let files = given.map(Given::drawn);
            self.wanted.push(Small {
                key,
                side,
                of,
                files,
            });
        }
        Some(Image::default())
    }

    /// What the field `field` of the thing `item` looks like in its line: its model as it is made,
    /// it in its clothes, and its colors.
    fn in_line(&mut self, ctx: &Context, item: ItemId, field: &str) -> Image {
        let shape = self.shape.key().filter(|k| k.0 == item && !self.bare);
        let Some(shape) = shape.and_then(|_| self.shape.get().cloned()) else {
            return Image::default();
        };
        let mut one = |body: Body| {
            // The same look has the same picture, whatever else of the thing is another.
            let key = look_key(body.setup, &body.objdesc);
            let key = hash(&(shape.given.n, key, IN_LINE));
            self.small((key, IN_LINE), move || Some(body.clone()))
        };
        match field {
            MODEL => shape.body.clone().and_then(|b| {
                one(Body {
                    objdesc: ObjDesc::default(),
                    ..b
                })
            }),
            CLOTHING if shape.rows.of.look.clothing_base.is_some() => {
                shape.body.clone().and_then(one)
            }
            COLOR | SHADE if !shape.colors.is_empty() => {
                let was = self.swatch.take().filter(|s| s.0 == shape.colors);
                let now = was.unwrap_or_else(|| {
                    let options = TextureOptions::LINEAR;
                    let picture = ctx.load_texture("colors", swatch(&shape.colors), options);
                    (shape.colors.clone(), picture)
                });
                Some(Image::from(self.swatch.insert(now).1.id()))
            }
            _ => None,
        }
        .unwrap_or_default()
    }
}

/// Side by side, the first of `colors`.
fn swatch(colors: &[[u8; 3]]) -> ColorImage {
    const SIDE: usize = 24;
    const MOST: usize = 4;
    let n = colors.len().clamp(1, MOST);
    let color = |i: usize| {
        let c = colors.get(i % SIDE * n / SIDE);
        c.map_or(Color32::TRANSPARENT, |c| {
            Color32::from_rgb(c[0], c[1], c[2])
        })
    };
    ColorImage::new([SIDE, SIDE], (0..SIDE * SIDE).map(color).collect())
}

fn hash(what: &impl std::hash::Hash) -> u64 {
    use std::hash::{DefaultHasher, Hasher as _};
    let mut h = DefaultHasher::new();
    what.hash(&mut h);
    h.finish()
}

fn couldnt(month: &str, why: &str) -> Said {
    Said {
        words: format!("Couldn't read {month}'s DAT files: {why}"),
        act: None::<Act>,
    }
}

impl Now<'_> {
    /// Whether `thing` is of a kind that looks like something, and someone gave files to see it
    /// with.
    fn has_shape(&self, thing: &Thing) -> bool {
        self.files.are_given() && self.schema().can_have(thing.kind, MODEL)
    }

    /// Whether the month that is worked in has its own files here.
    fn has_own_files(&self) -> bool {
        let months = self.files.months(self);
        months.is_some_and(|m| lack(&m, self.at, "").is_none())
    }

    /// Whether another value can be chosen for `field` of `thing`, whose form is shown, by how it
    /// looks with it.
    pub(crate) fn can_choose_shape(&self, thing: &Thing, field: &str) -> bool {
        let can = self.has_shape(thing) && self.schema().can_have(thing.kind, field);
        can && thing.can_edit() && !self.shapes.borrow().lacks
    }

    /// What `field` of the thing whose form is shown looks like in its line, when it is one that is
    /// chosen by how the thing looks with it and there are files to see that with.
    pub(crate) fn shape_in_line(&self, ctx: &Context, thing: &Thing, field: &str) -> Option<Image> {
        let mut shapes = self.shapes.borrow_mut();
        let is = is_shape(field) && self.has_shape(thing) && !shapes.lacks;
        is.then(|| shapes.in_line(ctx, thing.item, field))
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: who has the one picture of what is looked at)
    use super::*;
    use lyceum_window::{App, Frame, Gpu, Offscreen};

    #[test]
    fn a_page_has_the_picture_from_the_first_and_not_only_once_its_files_are_there() {
        let (ctx, mut shapes) = (Context::default(), Shapes::default());
        let mut frame = |paged: bool| {
            shapes.begin(&ctx, false);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if paged {
                    shapes.on_page(ui, ui.max_rect(), (1, None), None, "it");
                }
            });
            out.textures_delta.clear();
            shapes.is_on_page()
        };
        assert!(!frame(false) && frame(true));
        // The form is drawn before the page in some frames, and after it in others.
        assert!(frame(false) && !frame(false));
    }

    /// A page that has the picture as long as it is `paged`, and whether the form had it last.
    struct Paged {
        jobs: Jobs,
        shapes: Shapes,
        paged: bool,
        in_the_form: bool,
    }

    impl App for Paged {
        fn ui(&mut self, ui: &mut egui::Ui, _: &mut Frame<'_>) {
            self.shapes.begin(ui.ctx(), false);
            self.in_the_form = !self.shapes.is_on_page();
            if self.paged {
                let rect = ui.max_rect();
                self.shapes.on_page(ui, rect, (1, None), None, "it");
            }
            self.shapes.end(&self.jobs);
        }
    }

    #[test]
    fn the_form_has_the_picture_again_without_anybody_moving_the_pointer() {
        let gpu = Gpu::imaginary().unwrap();
        let mut w = Offscreen::new(&gpu, [100, 100], 1.0, |setup| {
            Ok(Paged {
                jobs: Jobs::new(setup.waker),
                shapes: Shapes::default(),
                paged: true,
                in_the_form: false,
            })
        })
        .unwrap();
        w.wake().wake();
        assert!(!w.app().in_the_form);
        w.app_mut().paged = false;
        w.wake();
        assert!(w.app().in_the_form);
    }
}
