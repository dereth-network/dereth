//! A model of a person's own becomes one of the world: where it is from, what it is called, what of it
//! is in the way of who walks there; and what it is for, when that is a weenie, or parts of a body
//! that wears a look.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_artwork::model_import::{node_model, worn::part_of, Collision};
use egui::{vec2, Rect, ScrollArea, Ui};
use lyceum_annals::brought::{Borrows, Numbers, Place, Says};
use lyceum_annals::tell::{count, number};
use lyceum_annals::{Act, ItemId, What};
use lyceum_foundry::clothing_edit::{self as edit, Named, PartChange};
use lyceum_foundry::picture_import::{Picture, LONGEST};
use lyceum_foundry::scene_import::{Model, Rests};
use lyceum_looks::start::Colors;
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_window::Browse;

use super::dye::{self, Areas};
use super::look::{self, says, Takes};
use super::send::note;
use super::take::path;
use super::texture::{line, name_of};
use super::tried::Trial;
use crate::art::{Names, New, Own, Sort};
use crate::doer::Order;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::paths;
use crate::shape::{Given, MODEL};
use crate::thing::Thing;

mod seen;

use seen::{Asked, Made, Worn};

/// How wide the names of the fields are, and the column they are in beside the picture.
const NAMES: f32 = 100.0;
const COLUMN: f32 = 440.0;
/// Below this the picture stands under them.
const NARROW: f32 = 760.0;
/// How high the picture is at most.
const HIGH: f32 = 560.0;
/// The largest file that is read.
const LARGEST: u64 = 64 << 20;
/// The pack one is in for its picture that is for no look; no world has one of that name.
const TRIED: &str = "model-that-is-tried";
/// What the files of models end in.
const ENDS: [&str; 2] = ["glb", "gltf"];
/// What of a model is in the way, by what a person calls it.
const COLLISIONS: [(Collision, &str); 4] = [
    (Collision::Mesh, "Same as the model"),
    (Collision::Cylinder, "Cylinder"),
    (Collision::Sphere, "Sphere"),
    (Collision::None, "None"),
];

/// Whether the file at `path` may be a model to bring in.
pub(crate) fn is_one(path: &Path) -> bool {
    let end = path.extension().and_then(|e| e.to_str());
    end.is_some_and(|e| ENDS.iter().any(|o| o.eq_ignore_ascii_case(e)))
}

/// Whether `thing` can get a model of a person's own.
pub(crate) fn can(now: &Now<'_>, thing: &Thing) -> bool {
    let asked = look::why_not(now).is_none() && now.files.are_given() && thing.can_edit();
    asked && now.schema().can_have(thing.kind, MODEL)
}

/// What a model is for.
#[derive(Clone, Debug, PartialEq)]
pub enum For {
    /// A thing that is to look like it.
    Thing(ItemId),
    /// Parts of a body that wears a look.
    Look(Box<Wear>),
}

/// A look of the world's own, on a body, that gets a model on some of its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Wear {
    pub place: Place,
    pub name: String,
    /// The part that was chosen.
    pub part: u32,
    /// The body, and the others that get the same.
    pub setup: u32,
    pub others: Vec<u32>,
    /// The colors it is seen in.
    pub colors: Colors,
    /// How it lies when it is dropped, or why no mesh can be made for that; nothing when the body is
    /// no person's.
    pub lies: Option<Result<Lies, &'static str>>,
    /// The colors the look gets with the first thing that is dyed.
    pub takes: Option<Takes>,
}

/// How what a look puts on a person lies on the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Lies {
    /// The setup of the item, and how that puts down its part.
    pub setup: u32,
    pub rests: Rests,
    /// The look has something there.
    pub had: bool,
    /// The parts of the person it has something on.
    pub worn: Vec<u32>,
}

/// What a picture of it is of: the file, how often it was read, the picture of the world, the files,
/// what of it is in the way, the parts its meshes are for, and where dyes color it.
type Key = (
    PathBuf,
    u32,
    u64,
    u32,
    usize,
    BTreeMap<String, u32>,
    Option<(PathBuf, u32)>,
);

/// The page of it.
pub(crate) struct Importing {
    pub file: Option<PathBuf>,
    pub what: Option<For>,
    /// What the person calls it, once they said so.
    called: Option<String>,
    /// How often the file was to be read again.
    again: u32,
    read: Slot<(PathBuf, u32), Result<Arc<Model>, String>>,
    /// Which of [`COLLISIONS`].
    collision: usize,
    /// The part each mesh is for that the person said it of.
    parts: BTreeMap<String, u32>,
    dyes: Areas,
    seen: Slot<Key, Result<Arc<Made>, String>>,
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

/// The model in the file at `path`.
fn read(path: &Path) -> Result<Arc<Model>, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > LARGEST {
        return Err(format!("it is larger than {} MB", LARGEST >> 20));
    }
    Model::read(path).map(Arc::new)
}

/// The look `wear` is of, as it is now.
fn look_of<'a>(now: &'a Now<'_>, wear: &Wear) -> Option<&'a Own> {
    now.picture.art().named(&wear.place, &wear.name)
}

/// The parts of a body, each with what a person calls it.
fn parts_of(given: &Given, setup: u32) -> Vec<(u32, String)> {
    let free = |files: &_| look::part::free(files, setup, &BTreeSet::new());
    let all = given.wardrobe.read(free);
    let name = |(n, name)| (n, look::part_name(name, n));
    all.into_iter().map(name).collect()
}

/// Where the fields of a page go, and the picture in three dimensions beside them.
pub(super) fn halves(ui: &Ui) -> (Rect, Rect) {
    let rest = ui.available_rect_before_wrap();
    let (fields, picture) = match rest.width() >= NARROW {
        true => {
            let middle = rest.min.x + COLUMN;
            (rest.with_max_x(middle), rest.with_min_x(middle + PAD * 2.0))
        }
        false => {
            let (above, below) = draw::cut(rest, rest.height() * 0.55);
            (above, below.with_min_y(below.min.y + PAD))
        }
    };
    let high = picture.height().min(HIGH);
    let picture = Rect::from_min_size(picture.min, vec2(picture.width(), high));
    (fields, picture)
}

impl Importing {
    pub fn new(file: Option<PathBuf>, what: Option<For>) -> Self {
        Self {
            file,
            what,
            called: None,
            again: 0,
            read: Slot::default(),
            collision: 0,
            parts: BTreeMap::new(),
            dyes: Areas::default(),
            seen: Slot::default(),
            form: FormState::default(),
        }
    }

    /// Has the file read again: someone may have worked on.
    pub fn ask_again(&mut self) {
        self.again += 1;
        self.dyes.ask_again();
    }

    /// Another file, or none.
    fn takes(&mut self, file: Option<PathBuf>) {
        (self.file, self.called) = (file, None);
        self.parts.clear();
        self.dyes.file = None;
    }

    /// The part the mesh `node` of `model` is for, as far as that is known.
    fn part(&self, model: &Model, wear: &Wear, node: &str) -> Option<u32> {
        let said = self.parts.get(node).copied().or_else(|| part_of(node));
        // One by itself is for the part it was asked for from.
        said.or_else(|| (model.nodes.len() == 1).then_some(wear.part))
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, PAD));
        let mut page = draw::area(ui, inner);
        let ui = &mut page;
        ui.spacing_mut().item_spacing.y = 6.0;
        draw::title(ui, "Import Model");
        if let Some(why) = look::why_not(now) {
            return note(ui, why);
        }
        if !now.files.are_given() {
            return note(ui, "Models can't be imported without the game's DAT files.");
        }
        let given = now.shapes.borrow_mut().given(now);
        let given = match given {
            Ok(given) => given,
            Err(said) => return says(ui, now, &said),
        };
        let (fields, picture) = halves(ui);
        let mut column = draw::area(ui, fields);
        ScrollArea::vertical()
            .id_salt("import model")
            .auto_shrink(false)
            .show(&mut column, |ui| self.fields(ui, now, given.as_ref()));
        let (Some(file), Some(Ok(_))) = (&self.file, self.read.get()) else {
            return;
        };
        let about = look::hash(&("model", file));
        let seen = match self.seen.get() {
            // There is nothing to wait for.
            Some(Err(_)) => return,
            Some(Ok(made)) => Some(&made.seen),
            None => None,
        };
        let given = seen.map(|s| Arc::clone(&s.given));
        let body = seen.map(|s| s.body.clone());
        let mut shapes = now.shapes.borrow_mut();
        shapes.on_page(ui, picture, (about, body), given, "Model");
    }

    fn fields(&mut self, ui: &mut Ui, now: &Now<'_>, given: Option<&Arc<Given>>) {
        let ink = Look::of(ui).ask.ink;
        let what = self.what.clone();
        let wear = match &what {
            Some(For::Look(wear)) => Some(wear),
            _ => None,
        };
        note(
            ui,
            match wear {
                Some(wear) if wear.lies.is_none() => {
                    "Drop a .glb or .gltf file on this window, or browse for it. Model each part \
                     where the one it replaces is, in meters, with Y up and the front toward -Z."
                }
                Some(_) => {
                    "Drop a .glb or .gltf file on this window, or browse for it. Model each part \
                     in its place on a standing body, in meters, with Y up and the front toward -Z."
                }
                None => {
                    "Drop a .glb or .gltf file on this window, or browse for it. It is measured in \
                     meters, with Y up."
                }
            },
        );
        let look = wear.and_then(|w| look_of(now, w));
        match &what {
            Some(For::Thing(item)) => {
                let thing = now.look(*item).filter(|t| t.can_edit());
                let Some(thing) = thing else {
                    return note(ui, "What this model was for can't be edited in this month.");
                };
                line(ui, "Apply To", &thing.title);
            }
            Some(For::Look(_)) => match look {
                Some(own) => line(ui, "Apply To", &own.title),
                None => return note(ui, "The look isn't there any more."),
            },
            None => {}
        }
        self.form.about("import a model");
        (self.form.names, self.form.from) = (NAMES, 0.0);
        let was = self.file.as_deref().map(|f| f.display().to_string());
        let field = Field::new("file", "File").nothing("Path of a .glb or .gltf file");
        let browse = Browse {
            title: "Import Model".to_owned(),
            kind: "glTF model".to_owned(),
            ends: ENDS.map(str::to_owned).to_vec(),
            ..Browse::default()
        };
        let is = was.as_deref().unwrap_or("");
        let asked = paths::asked(ui, now, &mut self.form, (field, is), browse, path);
        if let Some(file) = asked.into_iter().next() {
            self.takes(Some(file));
        }
        let Some(file) = self.file.clone() else {
            return;
        };
        let key = (file.clone(), self.again);
        let from = file.clone();
        self.read.want(now.jobs, &key, move || read(&from));
        let cant = |ui: &mut Ui, why: &str| {
            let words = format!("This file can't be used: {}.", why.trim_end_matches('.'));
            ui.horizontal_wrapped(|ui| draw::say(ui, words, theme::text(), ink));
        };
        let model = match self.read.get().filter(|_| self.read.has(&key)) {
            None => return drop(draw::weak(ui, "Reading the model…")),
            Some(Err(why)) => return cant(ui, why),
            Some(Ok(model)) => Arc::clone(model),
        };
        let name = self.called.clone().unwrap_or_else(|| name_of(&file));
        let field = Field::new("called", "Name");
        if let Some(name) = field.text(ui, &mut self.form, &name).set {
            self.called = Some(name);
        }
        let [wide, deep, high] = model.size;
        let size = format!("{wide:.2} × {deep:.2} × {high:.2} m");
        line(ui, "Size", &size);
        line(ui, "Triangles", &number(model.triangles));
        let (pictures, resized) = model.pictures;
        if pictures > 0 {
            line(ui, "Textures", &number(pictures));
        }
        if resized > 0 {
            let words = format!(
                "The sides of a texture are 1, 2, 4, 8 … {LONGEST} pixels, so {} resized.",
                match (resized, pictures) {
                    (1, 1) => "it is".to_owned(),
                    (1, _) => "one of them is".to_owned(),
                    (n, _) => format!("{} of them are", number(n)),
                }
            );
            note(ui, &words);
        }
        // What a thing looks like by itself has no color schemes.
        let dyes = match (&what, model.dyed) {
            (Some(For::Thing(_)), _) => None,
            (Some(For::Look(wear)), _) if dye::is_apart(given, &wear.colors) => {
                line(ui, "Dye Areas", dye::APART);
                None
            }
            (Some(For::Look(wear)), _) if wear.colors.scheme.is_none() && wear.takes.is_none() => {
                line(ui, "Dye Areas", dye::NO_COLORS);
                None
            }
            (_, Ok(size)) => match self.dyes.show(ui, now, &mut self.form, size) {
                Ok(dyes) => dyes,
                Err(()) => return,
            },
            (_, Err(why)) => {
                line(ui, "Dye Areas", why);
                None
            }
        };
        if wear.is_none() {
            let names = COLLISIONS.map(|c| c.1);
            let field = Field::new("collision", "Collision");
            let answer = field.one_of(ui, &mut self.form, self.collision, &names);
            self.collision = answer.set.unwrap_or(self.collision);
        }
        let Some(given) = given else {
            return drop(draw::weak(ui, "Loading…"));
        };
        let (parts, open) = match wear {
            Some(wear) => self.meshes(ui, given, &model, wear),
            None => Default::default(),
        };
        let key = (
            file,
            self.again,
            now.picture.revision,
            given.n,
            self.collision,
            parts.clone(),
            dyes.as_ref().and(self.dyes.key()),
        );
        if let Some(months) = now.files.months(now) {
            let view = now.view();
            let pack = match wear {
                Some(wear) => {
                    let pack = view.pack(wear.place.pack);
                    (pack.name.clone(), pack.dir.clone())
                }
                None => (TRIED.to_owned(), PathBuf::from(TRIED)),
            };
            let asked = Asked {
                trial: Trial {
                    months,
                    picture: Arc::clone(now.picture),
                    at: now.at,
                    pack,
                    given: Arc::clone(given),
                },
                model: Arc::clone(&model),
                dyes: dyes.clone(),
                collision: self.collides(),
                worn: wear.zip(look).and_then(|(wear, look)| {
                    Some(Worn {
                        wear: Wear::clone(wear),
                        text: Arc::from(&*look.text),
                        table: look.id?,
                        parts: parts.clone(),
                    })
                }),
            };
            let make = move || asked.make().map(Arc::new);
            self.seen.want(now.jobs, &key, make);
        }
        let made = match self.seen.get().filter(|_| self.seen.has(&key)) {
            None => None,
            Some(Ok(made)) => Some(Arc::clone(made)),
            Some(Err(why)) if why.is_empty() => None,
            Some(Err(why)) => return cant(ui, why),
        };
        if let Some(open) = open {
            return note(ui, &open);
        }
        if let Some(said) = made.as_ref().and_then(|m| m.ground.as_deref()) {
            line(ui, "On the Ground", said);
        }
        let ready = made.is_some() && !now.is_busy();
        ui.add_space(4.0);
        let button = ui.horizontal(|ui| {
            ui.add_space(look::LINE);
            draw::main_button(ui, "Import", ready).clicked()
        });
        let Some(made) = made.filter(|_| button.inner && ready) else {
            return;
        };
        let made = (&*made.model, dyes.as_deref());
        match act(now, made, (&name, self.collides()), (&what, &parts)) {
            Ok(act) => {
                now.order(Order::Do(act), what.is_none());
                match what {
                    Some(_) => now.wish(Wish::Back),
                    None => self.takes(None),
                }
            }
            Err(why) => now.wish(Wish::Warn(why)),
        }
    }

    /// What of it is in the way: nothing of what is worn.
    fn collides(&self) -> Collision {
        match &self.what {
            Some(For::Look(_)) => Collision::None,
            _ => COLLISIONS[self.collision].0,
        }
    }

    /// The meshes of it, each with the part of the body it is for, which the person says where its
    /// name doesn't; and what is still to be said.
    fn meshes(
        &mut self,
        ui: &mut Ui,
        given: &Given,
        model: &Model,
        wear: &Wear,
    ) -> (BTreeMap<String, u32>, Option<String>) {
        let all = parts_of(given, wear.setup);
        let names: Vec<&str> = all.iter().map(|p| p.1.as_str()).collect();
        ui.add_space(4.0);
        draw::say(ui, "Parts", theme::bold(), Look::of(ui).text);
        for node in &model.nodes {
            let is = self.part(model, wear, node);
            let is = is.and_then(|n| all.iter().position(|p| p.0 == n));
            let field = Field::new(format!("mesh {node}"), node.as_str());
            let field = field.nothing("Choose a part…");
            let answer = field.one_of(ui, &mut self.form, is, &names);
            if let Some((n, _)) = answer.set.and_then(|i| all.get(i)) {
                self.parts.insert(node.clone(), *n);
            }
        }
        let mut out: BTreeMap<String, u32> = BTreeMap::new();
        let (mut open, mut twice) = (0, None);
        for node in &model.nodes {
            let part = self.part(model, wear, node);
            let part = part.and_then(|n| all.iter().find(|p| p.0 == n));
            let Some((n, called)) = part else {
                open += 1;
                continue;
            };
            if let Some((other, _)) = out.iter().find(|o| o.1 == n) {
                twice.get_or_insert_with(|| {
                    format!(
                        "{other} and {node} are both for {called}. Each part can have only one."
                    )
                });
                continue;
            }
            out.insert(node.clone(), *n);
        }
        let asks = "Choose the part of the body that each mesh is for";
        let open = match open {
            0 => None,
            1 => Some(format!("{asks}: one has none.")),
            n => Some(format!("{asks}: {} have none.", count(n, "mesh"))),
        };
        (out, twice.or(open))
    }
}

/// What the file of the look `wear` is of says, which says `text`, with the meshes of `model`, which
/// is called `name`, on `parts` of each of its bodies, and the one for the ground there.
fn worn_by(
    text: &str,
    wear: &Wear,
    (name, model): (&str, &Model),
    parts: &BTreeMap<String, u32>,
    names: &Names,
) -> Result<String, String> {
    let lies = wear.lies.as_ref().and_then(|l| l.as_ref().ok());
    let mut text = Some(text.to_owned());
    for (node, part) in parts {
        let model = Named::Symbol(node_model(name, node)?);
        let wears = PartChange::Wears(model, Vec::new());
        for setup in std::iter::once(wear.setup).chain(wear.others.iter().copied()) {
            let put = Some(&wears);
            text = edit::set_part(
                text.as_deref(),
                &wear.name,
                &names.called(look::BODY, setup),
                *part,
                put,
            )?;
        }
    }
    if let Some((lies, node)) = lies.zip(model.ground.as_deref()) {
        let put = PartChange::Wears(Named::Symbol(node_model(name, node)?), Vec::new());
        text = edit::set_part(
            text.as_deref(),
            &wear.name,
            &names.called(look::BODY, lies.setup),
            0,
            Some(&put),
        )?;
    }
    text.ok_or_else(|| "nothing would be left of it".to_owned())
}

/// What brings `model` into the world with its dye areas, called `called`, and has `what` look like it: with `parts`, the
/// part of the body each of its meshes is for.
fn act(
    now: &Now<'_>,
    (model, dyes): (&Model, Option<&Picture>),
    (called, collision): (&str, Collision),
    (what, parts): (&Option<For>, &BTreeMap<String, u32>),
) -> Result<Act, String> {
    let view = now.view();
    let store = now.world.store.get();
    let store = store.ok_or("Models can't be added while changes to this world aren't kept.")?;
    let wear = match what {
        Some(For::Look(wear)) => Some(wear),
        _ => None,
    };
    // For a look it goes where that is, so that each has the other.
    let (at, pack) = match wear {
        Some(wear) => (usize::from(wear.place.layer), Some(wear.place.pack)),
        None => (now.at, None),
    };
    let new = New::called(&view, (at, pack), called)?;
    let file = format!("art/{}.glb", new.name);
    let sha256 = store.keep(&model.glb)?;
    let dyes = match dyes {
        Some(areas) => Some((new.dyes(), store.keep(&areas.png()?)?)),
        None => None,
    };
    // One of a person's own goes by its name.
    let body = wear.map(|w| {
        let names = Names::of(&view, w.place.pack);
        names.called(look::BODY, w.setup)
    });
    let body = body.as_ref().map(|b| (b, parts));
    let dye = dyes.as_ref().map(|d| d.0.as_str());
    let row = model.row((&new.name, called.trim(), &file, dye), collision, body);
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
        Some(For::Thing(item)) => {
            let thing = now.look(*item).ok_or("It isn't there any more.")?;
            let (id, its) = new.number(&view, at, Sort::Model)?;
            numbers = its;
            let turn = now.picture.turn(&thing, MODEL, Some(i64::from(id).into()));
            let (item, fields) = (thing.own.clone(), turn.into_iter().collect());
            more.push(What::Set { item, fields });
        }
        Some(For::Look(wear)) => {
            let own = look_of(now, wear).ok_or("The look isn't there any more.")?;
            let mut text = worn_by(
                &own.text,
                wear,
                (&new.name, model),
                parts,
                &Names::of(&view, wear.place.pack),
            )?;
            if let Some(takes) = wear.takes.as_ref().filter(|_| dyes.is_some()) {
                text = takes.with(&text, &wear.name)?;
                more.extend(takes.sets(now, at));
            }
            let path = wear.place.path.clone();
            more.push(brings(path, Says::Text(text), Numbers::new()));
        }
        None => {}
    }
    let mut all = vec![
        brings(new.path, Says::Text(row), numbers),
        brings(file, Says::Bytes(sha256), Numbers::new()),
    ];
    let dyes = dyes.map(|(file, sha256)| brings(file, Says::Bytes(sha256), Numbers::new()));
    all.extend(dyes);
    all.extend(more);
    Ok(Act {
        month: now.world.annals.layers[at].id.clone(),
        pack: pack.map(|p| view.pack(p).name.clone()),
        title: format!("New model: {}", called.trim()),
        what: What::Several(all),
        ..Act::default()
    })
}
