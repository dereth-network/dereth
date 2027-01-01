//! Edit Look: how a creature, armor or clothing looks, in a look of the world's own. One of the
//! game's is copied into the world first. Then its colors are changed, and what it puts on each part
//! of a body, and the picture shows it.
//!
//! A look is a copy of one the game's files have, and what is changed of it ([`edit`]): what
//! isn't is read from the files of the month, by a job of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::Hasher as _;
use std::sync::Arc;

use dereth_assets::motion::{ObjectEffect, TextureEffect};
use dereth_primitives::DataId;
use egui::{pos2, vec2, Color32, CornerRadius, Rect, ScrollArea, Sense, Slider, Ui};
use egui::{WidgetInfo, WidgetType};
use lyceum_annals::brought::{Borrows, Place, Says};
use lyceum_annals::meaning::Enum;
use lyceum_annals::tell::count;
use lyceum_annals::{Act, ItemId, Read, Turn, What};
use lyceum_foundry::clothing::recolored;
use lyceum_foundry::clothing_edit::{self as edit, Dye, Left, Named, PartChange, Undyed};
use lyceum_looks::scheme_colors;
use lyceum_looks::start::{self, Colors};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::tick::tick;
use lyceum_widgets::Image;
use serde::{Deserialize, Serialize};

use super::borrow;
use super::model::{For, Lies, Wear};
use super::send::note;
use super::{Among, Looked, Page};
use crate::art::{Names, New, Own, Sort};
use crate::doer::Order;
use crate::draw;
use crate::files::Said;
use crate::icons::Looks;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::shape::{worn, Given, CLOTHING, COLOR, MODEL, SHADE};
use crate::thing::{value, Thing};

mod along;
mod colors;
mod icon;
pub(crate) mod part;

pub(super) use along::not_on;
use along::{Along, Goes, Worn};
pub use colors::Takes;

/// How wide the colors are, and how wide the picture at least and at most.
const COLORS: f32 = 250.0;
const PICTURE: (f32, f32) = (240.0, 460.0);
/// Below this the picture stands over the rest.
const NARROW: f32 = 760.0;
/// So many colors of a scheme are shown.
const SWATCHES: usize = 6;
const SWATCH: f32 = 13.0;
/// How high the line of a part is.
const PART: f32 = 46.0;
/// Where a line begins, as the name of a field does.
pub(super) const LINE: f32 = 7.0;
/// What the body is called that isn't worn.
const GROUND: &str = "On the ground";
/// How wide the names of the fields of a look are.
const NAMES: f32 = 90.0;
/// The field with the palette under the colors of a look.
const UNDER: &str = "did.PaletteBase";
/// The field with how large a thing is drawn.
const SCALE: &str = "float.DefaultScale";
/// What the lockfile calls the models parts are of, bodies, the textures on them, and icons.
const MESH: &str = "gfxobj";
pub(super) const BODY: &str = "setup";
const TEXTURE: &str = "surface-texture";
const ICON: &str = "render-surface";
/// How many lines there is room for, of the textures of a part.
const TEXTURES: usize = 4;
/// How a scheme looks that nobody dyed.
const PLAIN: Dye = Dye {
    tint: None,
    brightness: 1.0,
};

/// The page of one look.
#[derive(Debug)]
pub(crate) struct Looking {
    pub of: Looked,
    form: FormState,
    /// What the copy is to be called, and whether all that wear the look get it.
    called: Option<String>,
    all: bool,
    wearers: Slot<(u64, usize, &'static str, u32), Arc<Vec<ItemId>>>,
    facts: Slot<Key, Arc<Facts>>,
    /// Whether the part that is chosen has colors from what else is worn.
    borrows: Slot<(Key, Option<u32>, Option<u32>), bool>,
    /// What goes on the other bodies with the textures of the part that is chosen.
    along: Slot<Goes, Arc<BTreeMap<u32, Along>>>,
    /// It was seen before.
    begun: bool,
    /// What it is shown on, and whether the person asked for that; in which colors, and the shade
    /// of those.
    setup: Option<u32>,
    asked: bool,
    /// The texture of the part that is chosen, by its place.
    texture: usize,
    /// The palette under its colors, of what wears it.
    under: Option<u32>,
    scheme: Option<u32>,
    shade: f64,
    /// Colors being chosen, which are written when the pointer lets go.
    held: Option<(u32, Dye)>,
    /// The part that is chosen, and whether what is done to it is done on every body.
    part: Option<u32>,
    every: bool,
    /// Whether a texture is laid on every part that has the same.
    same: bool,
    /// Whether another icon is for every color.
    icons: bool,
}

/// Where a person is on the page: what is chosen on it, and how the look is shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stand {
    setup: Option<u32>,
    asked: bool,
    under: Option<u32>,
    scheme: Option<u32>,
    shade: f64,
    part: Option<u32>,
    texture: usize,
    every: bool,
    same: bool,
    #[serde(default)]
    icons: bool,
}

/// What the facts are of: the files, what the look says, on which body, whether that was asked for,
/// and at which shade.
type Key = (u32, u64, Option<u32>, bool, u32);

/// What there is to know of a look of the world's own.
#[derive(Debug, Default)]
struct Facts {
    schemes: Vec<Scheme>,
    /// The bodies it dresses, each with what it is called.
    bodies: Vec<(u32, String)>,
    setup: Option<u32>,
    parts: Vec<Part>,
    /// The parts of that body it puts nothing on.
    free: Vec<(u32, String)>,
    /// The look of the game's it has its colors from, when it is a copy of none.
    dyes: Option<u32>,
    /// The one it can have them from, when it has no colors.
    takes: Option<u32>,
    /// The look of the game's it is a copy of, and the bodies and parts that one has something on.
    like: Option<u32>,
    brought: BTreeSet<(u32, u32)>,
}

/// One of its color schemes.
#[derive(Clone, Debug, PartialEq)]
struct Scheme {
    number: u32,
    /// What its colors are before they are changed: of which scheme of the look it is a copy of,
    /// and what they look like.
    from: Option<Undyed>,
    plain: Vec<[u8; 3]>,
    dye: Option<Dye>,
    /// Something is said of it, and it is taken out.
    changed: bool,
    out: bool,
    /// The look it is a copy of has one of this number.
    brought: bool,
    /// The icon of what has these colors, 0 when that has its own; and whether this look says so.
    icon: u32,
    icon_said: bool,
}

/// A texture of a part of a look, in whose place another is to be laid.
#[derive(Clone, Debug, PartialEq)]
pub struct Lay {
    /// What a person calls the look and the part.
    pub called: String,
    /// The look.
    pub place: Place,
    pub name: String,
    pub part: u32,
    /// The other parts that get it too, as they have the same.
    pub parts: Vec<u32>,
    /// The body, and the texture as the part's model has it there.
    pub setup: u32,
    pub old: u32,
    /// The other bodies that get the same, each with the texture that goes with that one there.
    pub others: Vec<(u32, u32)>,
    /// Those that are to get it and can't, by what a person calls them.
    pub but: Vec<String>,
    /// The colors it is seen in, and those the look gets with the first thing that is dyed.
    pub colors: Colors,
    pub takes: Option<Takes>,
    /// Dyes can color what is laid there.
    pub dyed: bool,
}

/// What it puts on a part of the body.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    number: u32,
    name: String,
    changed: bool,
    /// Nothing, when it is taken out; or something that isn't in the game's files.
    put: Option<ObjectEffect>,
    bare: bool,
    /// Color schemes change its model.
    dyed: bool,
    /// The textures of its model, each with the one that is laid in its place, and whether that is
    /// another than the game lays there.
    textures: Vec<(u32, u32, bool)>,
}

/// What a change of a part puts there, whose own models and textures have these `names`.
fn put_by(names: &Names, number: u32, change: &PartChange) -> Option<ObjectEffect> {
    let id = |kind: &str, n: &Named| names.id(kind, n).map(DataId);
    let PartChange::Wears(model, laid) = change else {
        return None;
    };
    let laid = laid.iter().map(|(old, new)| {
        Some(TextureEffect {
            old_texture: id(TEXTURE, old)?,
            new_texture: id(TEXTURE, new)?,
        })
    });
    Some(ObjectEffect {
        part_num: number,
        object_id: id(MESH, model)?,
        texture_effects: laid.collect::<Option<_>>()?,
    })
}

/// `colors` changed by `dye`.
fn dyed(colors: &[[u8; 3]], dye: Dye) -> Vec<[u8; 3]> {
    let one = |[r, g, b]: &[u8; 3]| {
        let argb = u32::from_be_bytes([0xFF, *r, *g, *b]);
        let [_, r, g, b] = recolored(argb, dye.tint, dye.brightness).to_be_bytes();
        [r, g, b]
    };
    colors.iter().map(one).collect()
}

/// What a person calls the part `name` of a body.
pub(super) fn part_name(name: Option<&str>, n: u32) -> String {
    match name {
        Some(name) => draw::capital(&name.replace('_', " ")),
        None => format!("Part {n}"),
    }
}

impl Facts {
    /// Of the look `name`, of which `text` says what is changed, shown on the body `setup` when it
    /// dresses that.
    fn of(
        given: &Given,
        names: &Names,
        (text, name): (&str, &str),
        (setup, asked): (Option<u32>, bool),
        shade: f64,
    ) -> Self {
        let said = edit::said(Some(text), name).unwrap_or_default();
        // The parts it says something of, each with the number of its body.
        let says: BTreeSet<(u32, u32)> = said
            .parts
            .iter()
            .filter_map(|(body, n)| Some((names.id(BODY, body)?, *n)))
            .collect();
        given.wardrobe.read(|files| {
            use dereth_rules::appearance::LookFiles as _;
            let like = said.like;
            let table = like.and_then(|id| files.clothing(id));
            let colored = like.or(said.dyes);
            let has = colored.and_then(|id| files.clothing(id)).map(|t| {
                let mut has = t.palette_templates.clone();
                if like.is_none() {
                    // It has neither that one's icons nor what that calls its own colors.
                    has.remove(&0);
                    has.values_mut().for_each(|s| s.icon = DataId(0));
                }
                has
            });
            let has = has.as_ref();
            let mut numbers: BTreeSet<u32> = said.schemes.keys().copied().collect();
            numbers.extend(has.into_iter().flat_map(|t| t.keys().copied()));
            let scheme = |number: u32| {
                let written = said.schemes.get(&number);
                let starts = edit::starts_as(Some(text), name, number).unwrap_or(number);
                let of = colored.zip(Some(starts));
                let icon = said.icons.get(&number);
                let own = has.and_then(|t| t.get(&starts)).map_or(0, |t| t.icon.0);
                Scheme {
                    number,
                    from: of.and_then(|(t, s)| start::undyed(files, t, s)),
                    plain: of.map_or_else(Vec::new, |(t, s)| scheme_colors(files, t, s, shade)),
                    dye: written.and_then(|w| w.0),
                    changed: written.is_some(),
                    out: written.is_some_and(|w| w.1),
                    brought: has.is_some_and(|t| t.contains_key(&number)),
                    icon: icon.map_or(Some(own), |i| names.id(ICON, i)).unwrap_or(0),
                    icon_said: icon.is_some(),
                }
            };
            let schemes: Vec<Scheme> = numbers.into_iter().map(scheme).collect();
            // One that is a copy of none changes what the model of each body has by itself.
            let plain = |s: u32| -> Vec<ObjectEffect> {
                let all = (0..).zip(files.setup_parts(s));
                let one = |(part_num, model)| ObjectEffect {
                    part_num,
                    object_id: DataId(model),
                    texture_effects: Vec::new(),
                };
                all.map(one).collect()
            };
            let made: BTreeMap<DataId, Vec<ObjectEffect>> = match like {
                Some(_) => BTreeMap::new(),
                None => {
                    let all: BTreeSet<u32> = says.iter().map(|p| p.0).collect();
                    all.into_iter().map(|s| (DataId(s), plain(s))).collect()
                }
            };
            let bases = match like {
                Some(_) => table.as_ref().map(|t| &t.clothing_bases),
                None => Some(&made),
            };
            let all = bases.into_iter().flat_map(|b| b.keys().map(|s| s.0));
            // And those it has something on that the look it is a copy of doesn't dress.
            let more = says.iter().map(|p| p.0);
            let mut all: BTreeSet<u32> = all.chain(more).collect();
            // One that only has colors dresses nobody, and can get parts for who has it.
            if all.is_empty() {
                all.extend(setup);
            }
            let all: Vec<u32> = all.into_iter().collect();
            // What people wear lies there by itself as well, when it is dropped.
            let others = all.iter().filter(|s| start::people(files, **s).is_empty());
            let is_worn = others.count() == 1 && all.len() > 1;
            let bodies: Vec<(u32, String)> = all
                .into_iter()
                .map(|s| {
                    let name = match start::people(files, s).as_slice() {
                        [] if is_worn => GROUND.to_owned(),
                        [] => format!("Model 0x{s:08X}"),
                        [(heritage, sex)] => format!("{heritage} {sex}"),
                        [(_, sex), ..] => format!("Human {sex}"),
                    };
                    (s, name)
                })
                .collect();
            let is = |s: &u32| bodies.iter().any(|b| b.0 == *s);
            let human = || bodies.iter().find(|b| b.1.starts_with("Human"));
            let first = || human().or(bodies.first()).map(|b| b.0);
            // Of what people wear, the one on the ground is seen when it is asked for.
            let lies = |s: &u32| {
                let of = bodies.iter().find(|b| b.0 == *s);
                of.is_some_and(|b| b.1 == GROUND)
            };
            let setup = setup.filter(is).filter(|s| asked || !lies(s));
            let setup = setup.or_else(first);
            let on = |s: u32| {
                let bases = bases.and_then(|b| b.iter().find(|b| b.0 .0 == s));
                let mut parts: BTreeMap<u32, Option<&ObjectEffect>> = BTreeMap::new();
                for e in bases.into_iter().flat_map(|b| b.1) {
                    parts.insert(e.part_num, Some(e));
                }
                for (_, n) in says.iter().filter(|(b, _)| *b == s) {
                    parts.entry(*n).or_default();
                }
                let part = |(number, base): (u32, Option<&ObjectEffect>)| {
                    let change = edit::part(Some(text), name, &names.called(BODY, s), number);
                    let put = match &change {
                        Some(change) => put_by(names, number, change),
                        None => base.cloned(),
                    };
                    let textures = put.as_ref().map(|e| {
                        let same = base.filter(|b| b.object_id == e.object_id);
                        let was = same.map(|b| part::textures(given, b));
                        let all = part::textures(given, e).into_iter().enumerate();
                        let all = all.map(|(i, (old, new))| {
                            let was = was.as_ref().map_or(old, |w| w[i].1);
                            (old, new, new != was)
                        });
                        all.collect()
                    });
                    let store = given.wardrobe.store();
                    let model = put.as_ref().map(|e| e.object_id.0);
                    Part {
                        number,
                        dyed: model.is_some_and(|id| start::is_dyed(store, id)),
                        name: part_name(start::part(files, s, number), number),
                        changed: match like {
                            Some(_) => change.is_some(),
                            None => put.as_ref() != base,
                        },
                        textures: textures.unwrap_or_default(),
                        put,
                        bare: change == Some(PartChange::Bare),
                    }
                };
                parts.into_iter().map(part).collect()
            };
            let parts: Vec<Part> = setup.map_or_else(Vec::new, on);
            let had: BTreeSet<u32> = parts.iter().map(|p| p.number).collect();
            let free = setup.map_or_else(Vec::new, |s| part::free(files, s, &had));
            let free = free.into_iter().map(|(n, name)| (n, part_name(name, n)));
            let worn: Vec<(u32, u32)> = says.iter().copied().collect();
            let has_none = colored.is_none() && schemes.is_empty();
            let takes = has_none.then(|| start::colors_for(files, &worn)).flatten();
            let brought = bases.into_iter().flatten();
            let brought = brought.flat_map(|(s, all)| all.iter().map(|e| (s.0, e.part_num)));
            Self {
                schemes,
                dyes: said.dyes,
                takes,
                free: free.collect(),
                brought: brought.collect(),
                like,
                parts,
                setup,
                bodies,
            }
        })
    }

    /// What the body `setup` has on its part `part` by itself, for a look that is a copy of none.
    fn plain(&self, given: &Given, setup: u32, part: u32) -> Option<PartChange> {
        use dereth_rules::appearance::LookFiles as _;
        let has = self.brought.contains(&(setup, part));
        let all = has.then(|| given.wardrobe.read(|files| files.setup_parts(setup)))?;
        let model = all.get(usize::try_from(part).ok()?)?;
        Some(PartChange::Wears(Named::Id(*model), Vec::new()))
    }

    fn scheme(&self, number: u32) -> Option<&Scheme> {
        self.schemes.iter().find(|s| s.number == number)
    }
}

/// The hundredths of a shade, which is how fine one is written.
fn hundredths(shade: f64) -> u32 {
    // LINT-OK: from none to a hundred of them.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (shade.clamp(0.0, 1.0) * 100.0).round() as u32;
    n
}

pub(super) fn hash(what: &impl std::hash::Hash) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    what.hash(&mut h);
    h.finish()
}

/// What the color schemes of looks are called.
fn color_names<'a>(now: &Now<'a>) -> Option<&'a Enum> {
    let schema = now.schema();
    let mut all = schema.meaning.enums_of(schema.classes()?, COLOR);
    all.next().map(|e| e.1)
}

/// The number in the field `field` of `thing`.
pub(super) fn id_in(now: &Now<'_>, thing: &Thing, field: &str) -> Option<u32> {
    let view = now.view();
    let id = value(&view, &thing.state, field)?.int()?;
    u32::try_from(id).ok().filter(|id| *id != 0)
}

/// Why no look can be made or changed in the month that is worked in, as a sentence: nothing where
/// one can.
pub(crate) fn why_not(now: &Now<'_>) -> Option<&'static str> {
    let annals = &now.world.annals;
    match () {
        () if annals.own_land => Some("Artwork of this world is edited in Edit Land & Dungeons."),
        () if now.is_others() => {
            Some("This month is part of another world, so it can't be edited.")
        }
        () => None,
    }
}

/// Whether the look of `thing` can be changed here: it has one to begin with, or a model that can get
/// one, and is one of the month's.
pub(crate) fn can(now: &Now<'_>, thing: &Thing) -> bool {
    let asked = why_not(now).is_none() && now.files.are_given() && thing.can_edit();
    let has = id_in(now, thing, CLOTHING).or_else(|| id_in(now, thing, MODEL));
    asked && has.is_some() && now.schema().can_have(thing.kind, CLOTHING)
}

impl Looking {
    pub fn new(of: Looked) -> Self {
        Self {
            of,
            form: FormState::default(),
            called: None,
            all: false,
            wearers: Slot::default(),
            facts: Slot::default(),
            borrows: Slot::default(),
            along: Slot::default(),
            begun: false,
            texture: 0,
            setup: None,
            asked: false,
            under: None,
            scheme: None,
            shade: 0.0,
            held: None,
            part: None,
            every: true,
            same: false,
            icons: false,
        }
    }

    /// Where a person is on it; nothing before there was something to see.
    pub fn stand(&self) -> Option<Stand> {
        self.begun.then_some(Stand {
            setup: self.setup,
            asked: self.asked,
            under: self.under,
            scheme: self.scheme,
            shade: self.shade,
            part: self.part,
            texture: self.texture,
            every: self.every,
            same: self.same,
            icons: self.icons,
        })
    }

    /// Has them there again.
    pub fn stands(&mut self, at: Stand) {
        self.begun = true;
        (self.setup, self.asked) = (at.setup, at.asked);
        (self.under, self.scheme, self.shade) = (at.under, at.scheme, at.shade);
        (self.part, self.texture) = (at.part, at.texture);
        (self.every, self.same, self.icons) = (at.every, at.same, at.icons);
    }

    pub fn title(&self, now: &Now<'_>) -> String {
        match &self.of {
            Looked::Of(item) => {
                let title = now.look(*item).map(|t| t.title.clone());
                title.map_or_else(|| "Look".to_owned(), |t| format!("{t}: Look"))
            }
            Looked::Own(place, name) => {
                let own = now.picture.art().named(place, name);
                own.map_or_else(|| "Look".to_owned(), |o| o.title.clone())
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, PAD));
        let mut page = draw::area(ui, inner);
        let ui = &mut page;
        if let Some(why) = why_not(now) {
            return note(ui, why);
        }
        let thing = match &self.of {
            Looked::Of(item) => now.look(*item),
            Looked::Own(..) => None,
        };
        let art = now.picture.art();
        let table = thing.as_ref().and_then(|t| id_in(now, t, CLOTHING));
        let own = match &self.of {
            Looked::Of(_) => table.and_then(|id| art.numbered(Sort::Look, id)),
            Looked::Own(place, name) => art.named(place, name),
        };
        match (own, &thing, table) {
            (Some(own), ..) => self.edits(ui, now, own, thing.as_deref()),
            (None, Some(thing), Some(table)) if thing.can_edit() => {
                self.copies(ui, now, thing, table);
            }
            (None, Some(thing), None) if thing.can_edit() => match id_in(now, thing, MODEL) {
                Some(setup) => self.starts(ui, now, thing, setup),
                None => note(ui, &format!("{} has no model.", thing.title)),
            },
            _ => note(ui, "This look isn't in the world any more."),
        }
    }

    /// The things that wear the look `table` in the month that is worked in, once they are counted.
    fn wear(&mut self, now: &Now<'_>, table: u32) -> Option<Arc<Vec<ItemId>>> {
        self.alike(now, CLOTHING, table)
    }

    /// How what `own` puts on the person that is seen lies on the ground: as the look has it there,
    /// or else what wears it.
    fn lies(
        &mut self,
        now: &Now<'_>,
        own: &Own,
        facts: &Facts,
        given: Option<&Arc<Given>>,
    ) -> Option<Result<Lies, &'static str>> {
        let (given, body) = (given?, facts.setup?);
        let people = |files: &_| start::people(files, body);
        if given.wardrobe.read(people).is_empty() {
            return None;
        }
        let wear = own.id.and_then(|id| self.wear(now, id));
        let all = wear.iter().flat_map(|all| all.iter());
        let all = all.filter_map(|item| {
            let thing = now.look(*item)?;
            let scale = value(&now.view(), &thing.state, SCALE).and_then(|v| v.number());
            Some((id_in(now, &thing, MODEL)?, scale.unwrap_or(1.0)))
        });
        let there = facts.bodies.iter().find(|b| b.1 == GROUND).map(|b| b.0);
        // Who has the body isn't dropped.
        let on = |s: u32| facts.bodies.iter().any(|b| b.0 == s);
        let fits = |(s, _): &(u32, f64)| there.map_or_else(|| !on(*s), |there| there == *s);
        let first = all.into_iter().find(fits);
        let Some((setup, scale)) = first.or(there.map(|s| (s, 1.0))) else {
            return Some(Err("Can't be made: no item uses this look yet."));
        };
        // LINT-OK: a scale.
        #[allow(clippy::cast_possible_truncation)]
        let rests = start::rests(given.wardrobe.store(), setup, scale as f32);
        let Some(rests) = rests else {
            return Some(Err("Can't be made: the item's model isn't just one part."));
        };
        // One that is a copy of none has the parts of the body itself as well.
        let worn = |p: &&Part| !p.bare && (facts.like.is_some() || p.changed);
        Some(Ok(Lies {
            setup,
            rests,
            had: there.is_some(),
            worn: facts.parts.iter().filter(worn).map(|p| p.number).collect(),
        }))
    }

    /// The things with `id` in the field `field`, which is their look or their model; of those with a
    /// model only the ones that have no look.
    fn alike(&mut self, now: &Now<'_>, field: &'static str, id: u32) -> Option<Arc<Vec<ItemId>>> {
        let key = (now.picture.revision, now.at, field, id);
        let picture = Arc::clone(now.picture);
        self.wearers.want(now.jobs, &key, move || {
            let view = picture.view();
            let (name, look) = (view.name_id(field), view.name_id(CLOTHING));
            let kinds = (0..view.annals.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
            let kinds = kinds.filter(|k| view.annals.schema.can_have(*k, CLOTHING));
            let mut items: Vec<ItemId> = kinds
                .flat_map(|k| view.annals.of_kind(k))
                .copied()
                .collect();
            items.extend(view.draft.made(view.annals));
            let wears = |item, state: &lyceum_annals::State| {
                let of = |name| view.value(state.get(name?)?.value).int();
                let plain = || of(look).is_none_or(|id| id == 0);
                (of(name)? == i64::from(id) && (name == look || plain())).then_some(item)
            };
            Arc::new(view.at(&items, key.1, wears))
        });
        let has = self.wearers.get().filter(|_| self.wearers.has(&key));
        has.cloned()
    }

    /// `thing` has a look of the game's: the person says what a copy of it is called, and who gets
    /// it.
    fn copies(&mut self, ui: &mut Ui, now: &Now<'_>, thing: &Thing, table: u32) {
        let lent = now.picture.art().borrowed(table);
        let words = format!(
            "{} has a look from {}. Make a copy of it for this world, then change the copy.",
            thing.title,
            lent.map_or_else(|| "the game".to_owned(), |l| borrow::from_month(&l.from))
        );
        let wear = self.wear(now, table);
        let asks = (&*words, "with this look", "Make a Copy");
        if let Some((called, who, _)) = self.names(ui, now, thing, asks, wear, table) {
            does(now, copy(now, &called, From::Table(table), &who));
        }
    }

    /// `thing` has only a model: the person says what its look is called, and who gets it.
    fn starts(&mut self, ui: &mut Ui, now: &Now<'_>, thing: &Thing, setup: u32) {
        let words = format!(
            "{} has only a model. Add a look to change its parts and textures.",
            thing.title
        );
        let wear = self.alike(now, MODEL, setup);
        // Who has a person's body looks like what they wear.
        let given = now.shapes.borrow_mut().given(now).ok().flatten();
        let people = given.map(|g| {
            g.wardrobe
                .read(|files| !start::people(files, setup).is_empty())
        });
        if people == Some(true) {
            draw::say(ui, "Edit Look", theme::title(), Look::of(ui).text);
            ui.add_space(4.0);
            let (view, at) = (now.view(), thing.month);
            let worn = worn(&view, (thing.kind, &thing.state), at);
            if worn.is_empty() {
                let words = format!(
                    "{}'s look comes from their clothing, and they wear none.",
                    thing.title
                );
                return note(ui, &words);
            }
            let words = format!(
                "{}'s look comes from their clothing. Edit the look of what they wear:",
                thing.title
            );
            note(ui, &words);
            for item in worn {
                let title = now.picture.words.title(&view, item, at);
                links(ui, |ui| {
                    if draw::link(ui, &title).clicked() {
                        now.wish(Wish::Open(Page::Look(Looked::Of(item))));
                    }
                });
            }
            return;
        }
        let asks = (&*words, "with this model", "Add Look");
        let Some((called, who, given)) = self.names(ui, now, thing, asks, wear, setup) else {
            return;
        };
        let parts = given.wardrobe.read(|files| {
            use dereth_rules::appearance::LookFiles as _;
            files.setup_parts(setup)
        });
        match parts.is_empty() {
            true => now.wish(Wish::Warn("The model has no parts.".to_owned())),
            false => does(now, copy(now, &called, From::Body(setup, &parts), &who)),
        }
    }

    /// The name of a new look for `thing` and who gets it, of those that `wear` the same, once the
    /// person pressed the button. What is asked: a sentence before it, what they have in common, and
    /// what the button says.
    fn names(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        thing: &Thing,
        (words, same, button): (&str, &str, &str),
        wear: Option<Arc<Vec<ItemId>>>,
        of: u32,
    ) -> Option<(String, Vec<ItemId>, Arc<Given>)> {
        draw::say(ui, "Edit Look", theme::title(), Look::of(ui).text);
        ui.add_space(4.0);
        note(ui, words);
        ui.add_space(10.0);
        let called = self.called.clone().unwrap_or_else(|| thing.title.clone());
        self.form.about(("copy", of));
        let answer = Field::new("called", "Name").text(ui, &mut self.form, &called);
        if let Some(name) = answer.set {
            self.called = Some(name);
        }
        ui.add_space(6.0);
        let many = wear.as_ref().map_or(1, |w| w.len());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.add_space(LINE);
            draw::weak(ui, "Apply To");
            if draw::way(ui, &format!("Only {}", thing.title), !self.all).clicked() {
                self.all = false;
            }
            if many > 1 {
                let words = format!("All {many} {same}");
                if draw::way(ui, &words, self.all).clicked() {
                    self.all = true;
                }
                if draw::link(ui, "Show").clicked() {
                    now.wish(Wish::Beside(wearing(&wear, "Same look")));
                }
            }
        });
        ui.add_space(10.0);
        let files = now.shapes.borrow_mut().given(now);
        let given = match files {
            Ok(given) => given,
            Err(said) => {
                says(ui, now, &said);
                return None;
            }
        };
        let ready = given.is_some() && wear.is_some() && !now.is_busy();
        let pressed = ui.horizontal(|ui| {
            ui.add_space(LINE);
            let pressed = draw::main_button(ui, button, ready).clicked();
            if borrow::can(now, thing) {
                ui.add_space(10.0);
                if draw::link(ui, "Borrow Look").clicked() {
                    now.wish(Wish::Open(Page::Borrow(thing.item)));
                }
            }
            pressed
        });
        let (given, wear) = given.zip(wear).filter(|_| pressed.inner && ready)?;
        let who = match self.all {
            true => wear.to_vec(),
            false => vec![thing.item],
        };
        Some((called, who, given))
    }

    /// Everything of a look of the world's own.
    fn edits(&mut self, ui: &mut Ui, now: &Now<'_>, own: &Own, thing: Option<&Thing>) {
        let files = now.shapes.borrow_mut().given(now);
        let given = match files {
            Ok(given) => given,
            Err(said) => return says(ui, now, &said),
        };
        self.head(ui, now, own);
        // One that isn't opened from a thing is seen as the first that wears it.
        let first = match thing {
            None if !self.begun => own.id.and_then(|id| self.wear(now, id)),
            _ => None,
        };
        let first = first.and_then(|all| now.look(*all.first()?));
        if let Some(thing) = thing.or(first.as_deref()).filter(|_| !self.begun) {
            // It is seen as the thing is, but on whoever wears it.
            self.setup = id_in(now, thing, MODEL);
            self.scheme = id_in(now, thing, COLOR);
            let view = now.view();
            let shade = value(&view, &thing.state, SHADE);
            self.shade = shade.and_then(|v| v.number()).unwrap_or(0.0);
            self.under = id_in(now, thing, UNDER);
            self.begun = true;
        }
        if let Some(given) = given.clone() {
            let shade = hundredths(self.shade);
            let on = (self.setup, self.asked);
            let key = (given.n, hash(&own.text), on.0, on.1, shade);
            let (text, name) = (Arc::clone(&own.text), own.name.clone());
            let (picture, pack) = (Arc::clone(now.picture), own.place.pack);
            self.facts.want(now.jobs, &key, move || {
                let shade = f64::from(shade) / 100.0;
                let names = Names::of(&picture.view(), pack);
                Arc::new(Facts::of(&given, &names, (&text, &name), on, shade))
            });
        }
        let Some(facts) = self.facts.get().cloned() else {
            draw::weak(ui, "Loading…");
            return;
        };
        ui.add_space(8.0);
        let rest = ui.available_rect_before_wrap();
        let (picture, rest) = if rest.width() < NARROW {
            draw::cut(rest, rest.height() * 0.45)
        } else {
            let wide = (rest.width() * 0.4).clamp(PICTURE.0, PICTURE.1);
            let at = rest.max.x - wide;
            (
                Rect::from_min_max(pos2(at, rest.min.y), rest.max),
                Rect::from_min_max(rest.min, pos2(at - 2.0 * PAD, rest.max.y)),
            )
        };
        let middle = (rest.min.x + COLORS).min(rest.center().x);
        let colors = Rect::from_min_max(rest.min, pos2(middle, rest.max.y));
        let parts = Rect::from_min_max(pos2(middle + 2.0 * PAD, rest.min.y), rest.max);
        self.colors(&mut draw::area(ui, colors), now, own, &facts);
        self.parts(
            &mut draw::area(ui, parts),
            now,
            (own, &facts),
            given.as_ref(),
        );
        self.seen(&mut draw::area(ui, picture), now, (own, &facts), given);
    }

    /// The textures of the model of the part `p`, which is `spot`, and what can be done to the one
    /// that is chosen, which goes `along` with those on the other bodies.
    fn textures(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        (p, facts): (&Part, &Facts),
        (spot, along): (&part::Spot, Option<Along>),
    ) {
        if p.textures.is_empty() {
            return;
        }
        ui.add_space(6.0);
        let own: Vec<&Own> = now.picture.art().sorted(Sort::Texture).collect();
        ScrollArea::vertical()
            .id_salt("look textures")
            .max_height(part::across(TEXTURES))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, (_, new, changed)) in p.textures.iter().enumerate() {
                    let own = own.iter().find(|o| o.id == Some(*new));
                    let words = match (own, p.textures.len()) {
                        (Some(own), _) => own.title.clone(),
                        (None, 1) => "Texture".to_owned(),
                        (None, _) => format!("Texture {}", i + 1),
                    };
                    let image = now.icon(Looks::Picture(*new));
                    let on = i == self.texture;
                    let ink = (*changed, false);
                    if picture_row(ui, (&words, ink), image, (on, part::ACROSS)).clicked() {
                        self.texture = i;
                    }
                }
            });
        let (Some((old, new, _)), Some(along)) = (p.textures.get(self.texture), along) else {
            return;
        };
        let has = |t: &(u32, u32, bool)| (t.0, t.1) == (*old, *new);
        let others = facts.parts.iter().filter(|o| o.number != p.number);
        let others = others.filter(|o| o.textures.iter().any(has));
        let mut parts: Vec<u32> = others.map(|o| o.number).collect();
        if !parts.is_empty() {
            let words = format!("Change on all {} parts with this texture", parts.len() + 1);
            tick(ui, &mut self.same, &words);
        }
        if !self.same {
            parts.clear();
        }
        let gets = |o: &&Part| o.number == p.number || parts.contains(&o.number);
        let dyed = facts.parts.iter().filter(gets).all(|o| o.dyed);
        let own = now.picture.art().named(&spot.place, &spot.name);
        let takes = own.and_then(|own| self.takes_of(now, own, facts));
        let lay = || {
            let art = now.picture.art();
            let look = art.named(&spot.place, &spot.name);
            let called = look.map_or("", |o| o.title.as_str());
            let what = match parts.len() {
                0 => spot.called.clone(),
                n => count(n + 1, "part"),
            };
            Lay {
                called: format!("{called}, {what}"),
                place: spot.place.clone(),
                name: spot.name.clone(),
                part: spot.part,
                parts: parts.clone(),
                setup: spot.colors.setup,
                old: *old,
                others: along.others.clone(),
                but: along.but.clone(),
                colors: spot.colors,
                takes: takes.clone(),
                dyed,
            }
        };
        links(ui, |ui| {
            if draw::link(ui, "Choose Texture…").clicked() {
                part::choose_texture(now, spot.clone(), lay());
            }
            if draw::link(ui, "Import Texture…").clicked() {
                now.wish(Wish::Open(Page::Texture(None, Some(Box::new(lay())))));
            }
        });
        if !along.but.is_empty() {
            note(ui, &along::not_on(&along.but));
        }
    }

    /// What it is called, what it is a copy of, and what wears it.
    fn head(&mut self, ui: &mut Ui, now: &Now<'_>, own: &Own) {
        draw::title(ui, &own.title);
        let wear = own.id.and_then(|id| self.wear(now, id));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            draw::weak(ui, "A look of this world ·");
            match wear.as_ref().map(|w| w.len()) {
                None => drop(draw::weak(ui, "Used by…")),
                Some(0) => drop(draw::weak(ui, "Not used by anything")),
                Some(n) => {
                    let words = format!("Used by {}", count(n, "entry"));
                    if draw::link(ui, &words).clicked() {
                        now.wish(Wish::Open(wearing(&wear, &own.title)));
                    }
                }
            }
        });
        for w in now.files.wrong(now).iter().flat_map(|all| all.iter()) {
            if w.place.as_ref() == Some(&own.place) && w.name.as_ref() == Some(&own.name) {
                draw::say(
                    ui,
                    draw::capital(&w.said),
                    theme::text(),
                    Look::of(ui).ask.ink,
                );
            }
        }
    }

    /// Its color schemes, and how the one that is chosen is colored.
    fn colors(&mut self, ui: &mut Ui, now: &Now<'_>, own: &Own, facts: &Facts) {
        let look = Look::of(ui);
        draw::say(ui, "Colors", theme::bold(), look.text);
        ui.add_space(2.0);
        let names = color_names(now);
        let word = |n: u32| names.map_or_else(|| format!("Color {n}"), |e| e.word(n.into()));
        if self.scheme.and_then(|n| facts.scheme(n)).is_none() {
            self.scheme = facts.schemes.iter().find(|s| !s.out).map(|s| s.number);
        }
        let below = 8.0 * (ROW + 6.0) + icon::SIDE;
        let high = (ui.available_height() - below).max(4.0 * ROW);
        ScrollArea::vertical()
            .id_salt("look colors")
            .max_height(high)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for s in &facts.schemes {
                    let held = self.held.filter(|h| h.0 == s.number).map(|h| h.1);
                    let dye = held.or(s.dye).unwrap_or(PLAIN);
                    let colors = dyed(&s.plain, dye);
                    let on = self.scheme == Some(s.number);
                    let of = (&*word(s.number), s.changed, s.out);
                    if row(ui, of, &colors, on).clicked() {
                        self.scheme = Some(s.number);
                        self.held = None;
                    }
                }
            });
        if facts.schemes.is_empty() {
            return self.no_colors(ui, now, own, facts);
        }
        let Some(s) = self.scheme.and_then(|n| facts.scheme(n)).cloned() else {
            return;
        };
        ui.add_space(8.0);
        self.dye(ui, now, own, &s);
        self.icon(ui, now, (own, facts), (&s, &word(s.number)));
        self.adds(ui, now, own, facts, &s);
    }

    /// The color and the brightness of the scheme `s`.
    fn dye(&mut self, ui: &mut Ui, now: &Now<'_>, own: &Own, s: &Scheme) {
        let written = s.dye.unwrap_or(PLAIN);
        let was = self.held.filter(|h| h.0 == s.number).map(|h| h.1);
        let was = was.unwrap_or(written);
        let mut dye = was;
        let can = s.from.as_ref().is_some_and(|f| !f.sets.is_empty()) && !s.out;
        ui.add_enabled_ui(can, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(LINE);
                draw::weak(ui, "Color");
                let mut rgb = dye.tint.map_or_else(
                    || s.plain.first().copied().unwrap_or([128; 3]),
                    |t| {
                        let [_, r, g, b] = t.to_be_bytes();
                        [r, g, b]
                    },
                );
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    dye.tint = Some(u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]));
                }
                if dye.tint.is_some() && draw::link(ui, "Clear").clicked() {
                    dye.tint = None;
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(LINE);
                draw::weak(ui, "Brightness");
                let slider = Slider::new(&mut dye.brightness, 0.2..=2.0);
                ui.add(slider.step_by(0.05).fixed_decimals(2));
            });
        });
        if dye != was {
            self.held = Some((s.number, dye));
        }
        // Written once, when the pointer lets go: each writing is one step to undo.
        let still = ui.input(|i| i.pointer.any_down()) || now.is_busy();
        if let (Some((_, dye)), false) = (self.held.filter(|h| h.0 == s.number), still) {
            self.held = None;
            if let Some(from) = s.from.as_ref().filter(|_| dye != written) {
                let plain = dye == PLAIN && from.like == s.number;
                let text = Some(&*own.text);
                let new = match plain {
                    true => edit::leave_scheme(text, &own.name, s.number, Left::AsItWas),
                    false => edit::dye(text, &own.name, s.number, from, dye),
                };
                writes(now, own, new);
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.add_space(LINE);
            let leave = |left: Left| {
                let text = Some(&*own.text);
                writes(
                    now,
                    own,
                    edit::leave_scheme(text, &own.name, s.number, left),
                );
            };
            if now.is_busy() {
                return;
            }
            if s.changed && s.brought && draw::link(ui, "Reset Color").clicked() {
                leave(Left::AsItWas);
            }
            if !s.out && draw::link(ui, "Remove Color").clicked() {
                leave(if s.brought { Left::Out } else { Left::Gone });
            }
        });
    }

    /// One more scheme, which starts as the scheme `s`.
    fn adds(&mut self, ui: &mut Ui, now: &Now<'_>, own: &Own, facts: &Facts, s: &Scheme) {
        let Some(from) = s.from.clone().filter(|_| !now.is_busy() && !s.out) else {
            return;
        };
        let words = color_names(now);
        let free: Vec<(u32, String)> = words
            .into_iter()
            .flat_map(|e| e.all())
            .filter_map(|(n, word)| Some((u32::try_from(n).ok()?, word.to_owned())))
            .filter(|(n, _)| *n > 0 && facts.scheme(*n).is_none())
            .collect();
        if free.is_empty() {
            return;
        }
        self.form.about(("colors", &own.place, &own.name));
        (self.form.names, self.form.from) = (NAMES, 0.0);
        let names: Vec<&str> = free.iter().map(|f| f.1.as_str()).collect();
        let field = Field::new("add", "Add Color");
        let field = field.nothing("Choose a name…").optional();
        let answer = field.one_of(ui, &mut self.form, None, &names);
        if let Some((n, _)) = answer.set.and_then(|i| free.get(i)) {
            let dye = s.dye.unwrap_or(PLAIN);
            let text = Some(&*own.text);
            if writes(now, own, edit::dye(text, &own.name, *n, &from, dye)) {
                self.scheme = Some(*n);
            }
        }
    }

    /// The parts of the body it puts something on, and what can be done to the one that is chosen.
    fn parts(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        (own, facts): (&Own, &Facts),
        given: Option<&Arc<Given>>,
    ) {
        let look = Look::of(ui);
        draw::say(ui, "Parts", theme::bold(), look.text);
        ui.add_space(2.0);
        let setup = facts.setup.unwrap_or(0);
        let colors = Colors {
            setup,
            table: facts.like.or(facts.dyes),
            scheme: self.scheme,
            shade: self.shade,
            under: self.under,
        };
        if !facts.parts.iter().any(|p| Some(p.number) == self.part) {
            self.part = facts.parts.first().map(|p| p.number);
        }
        let chosen = facts.parts.iter().find(|p| Some(p.number) == self.part);
        let many = many_of(chosen).min(TEXTURES);
        self.texture = self.texture.min(many_of(chosen).saturating_sub(1));
        let old = chosen.and_then(|p| p.textures.get(self.texture));
        let along = old.and_then(|t| self.along(now, (own, facts), given, t.0));
        let notes = along.as_ref().is_some_and(|a| !a.but.is_empty());
        let rows = if notes { 10.0 } else { 8.0 };
        let below = rows * (ROW + 6.0) + part::across(many);
        let high = (ui.available_height() - below).max(3.0 * PART);
        ScrollArea::vertical()
            .id_salt("look parts")
            .max_height(high)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for p in &facts.parts {
                    let put = given.zip(p.put.as_ref());
                    let image = put.map(|(g, put)| part::seen(now, g, colors, put));
                    let on = self.part == Some(p.number);
                    if part_row(ui, p, image.flatten(), on).clicked() {
                        self.part = Some(p.number);
                    }
                }
            });
        if facts.parts.is_empty() {
            let words = match facts.schemes.is_empty() {
                true => "This look puts nothing on this body.",
                false => {
                    "This look only changes the colors here. Add a part to change its model or \
                     texture."
                }
            };
            note(ui, words);
        }
        ui.add_space(8.0);
        if facts.others().next().is_some() {
            tick(ui, &mut self.every, "Change on all bodies");
        }
        let others = facts.others().map(|b| b.0);
        let others: Vec<u32> = others.filter(|_| self.every).collect();
        let spot = |number: u32, called: &str, put: Option<ObjectEffect>| part::Spot {
            place: own.place.clone(),
            name: own.name.clone(),
            others: others.clone(),
            part: number,
            called: called.to_owned(),
            colors,
            now: put,
        };
        let chosen = facts.parts.iter().find(|p| Some(p.number) == self.part);
        if let Some(p) = chosen.filter(|_| !now.is_busy()) {
            let all = || std::iter::once(setup).chain(others.iter().copied());
            let changes = |to: &dyn Fn(u32) -> Option<PartChange>| {
                let all: Vec<_> = all().map(|s| (s, to(s))).collect();
                let names = Names::of(&now.view(), own.place.pack);
                writes(
                    now,
                    own,
                    part::changed(&names, (&own.text, &own.name), p.number, &all),
                );
            };
            links(ui, |ui| {
                if draw::link(ui, "Choose Part…").clicked() {
                    part::choose(now, spot(p.number, &p.name, p.put.clone()));
                }
                if draw::link(ui, "Import Model…").clicked() {
                    let wear = Wear {
                        place: own.place.clone(),
                        name: own.name.clone(),
                        part: p.number,
                        setup,
                        others: others.clone(),
                        colors,
                        lies: self.lies(now, own, facts, given),
                        takes: self.takes_of(now, own, facts),
                    };
                    now.wish(Wish::Open(Page::Model(
                        None,
                        Some(For::Look(Box::new(wear))),
                    )));
                }
                // A part of the model itself is there as long as the model is.
                let own = facts.like.is_none() && facts.brought.contains(&(setup, p.number));
                if !p.bare && !own && draw::link(ui, "Remove Part").clicked() {
                    // One the look it is a copy of hasn't got just goes.
                    let had = |s| facts.brought.contains(&(s, p.number));
                    changes(&|s| had(s).then_some(PartChange::Bare));
                }
                if p.changed && draw::link(ui, "Reset Part").clicked() {
                    changes(&|s| match facts.like {
                        Some(_) => None,
                        None => facts.plain(given?, s, p.number),
                    });
                }
            });
            self.textures(
                ui,
                now,
                (p, facts),
                (&spot(p.number, &p.name, p.put.clone()), along),
            );
        }
        if facts.free.is_empty() {
            return;
        }
        self.form.about(("colors", &own.place, &own.name));
        (self.form.names, self.form.from) = (NAMES, 0.0);
        let names: Vec<&str> = facts.free.iter().map(|f| f.1.as_str()).collect();
        let field = Field::new("add part", "Add Part");
        let field = field.nothing("Choose a part…").optional();
        let answer = field.one_of(ui, &mut self.form, None, &names);
        if let Some((n, name)) = answer.set.and_then(|i| facts.free.get(i)) {
            self.part = Some(*n);
            part::choose(now, spot(*n, name, None));
        }
    }

    /// The picture of it, on one of the bodies it dresses.
    fn seen(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        (own, facts): (&Own, &Arc<Facts>),
        given: Option<Arc<Given>>,
    ) {
        let borrows = self.borrows(now, (own, facts), given.as_ref());
        let rows = if borrows { 5.0 } else { 3.0 };
        let foot = rows * (ROW + 4.0);
        let (view, foot) = {
            let rest = ui.available_rect_before_wrap();
            draw::cut(rest, rest.height() - foot)
        };
        let chosen = (facts.setup, own.id);
        let body = given.as_ref().zip(chosen.0.zip(chosen.1));
        let body = body.map(|(given, (setup, table))| {
            let shade = self.scheme.map(|_| self.shade);
            let on = |files: &_| start::on(files, setup, table, self.scheme, shade, self.under);
            given.wardrobe.read(on)
        });
        let about = hash(&("look", &own.place, &own.name));
        now.shapes
            .borrow_mut()
            .on_page(ui, view, (about, body), given, &own.title);
        let mut foot = draw::area(ui, foot);
        let ui = &mut foot;
        ui.add_space(6.0);
        self.form.about(("colors", &own.place, &own.name));
        (self.form.names, self.form.from) = (NAMES, 0.0);
        if facts.bodies.len() > 1 {
            let names: Vec<&str> = facts.bodies.iter().map(|b| b.1.as_str()).collect();
            let at = facts.bodies.iter().position(|b| Some(b.0) == facts.setup);
            let field = Field::new("on", "Preview on");
            let answer = field.one_of(ui, &mut self.form, at, &names);
            if let Some(body) = answer.set.and_then(|i| facts.bodies.get(i)) {
                (self.setup, self.asked) = (Some(body.0), true);
            }
        }
        // It chooses among the colors of a scheme.
        if !facts.schemes.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(LINE);
                draw::weak(ui, "Shade");
                let slider = Slider::new(&mut self.shade, 0.0..=1.0);
                ui.add(slider.step_by(0.01).fixed_decimals(2));
            });
        }
        if borrows {
            note(
                ui,
                "Some colors of this part come from other clothes the character wears.",
            );
        }
    }

    /// Whether the part that is chosen has colors neither this look nor the body of a person in it
    /// sets.
    fn borrows(
        &mut self,
        now: &Now<'_>,
        (own, facts): (&Own, &Arc<Facts>),
        given: Option<&Arc<Given>>,
    ) -> bool {
        let key = self.facts.key().cloned();
        let (Some(key), Some(given), Some(setup)) = (key, given, facts.setup) else {
            return false;
        };
        let key = (key, self.part, self.scheme);
        let (part, scheme) = (self.part, self.scheme);
        let (given, facts) = (Arc::clone(given), Arc::clone(facts));
        let (table, under) = (own.id.unwrap_or(0), self.under);
        self.borrows.want(now.jobs, &key, move || {
            let part = facts.parts.iter().find(|p| Some(p.number) == part);
            let Some(put) = part.and_then(|p| p.put.as_ref()) else {
                return false;
            };
            let all: Vec<u32> = part::textures(&given, put).iter().map(|t| t.1).collect();
            let looks = given.wardrobe.read(|files| {
                start::skin(files, setup)?;
                Some(start::on(files, setup, table, scheme, None, under).objdesc)
            });
            looks.is_some_and(|l| start::borrows(given.wardrobe.store(), &l, &all))
        });
        // Until that is known it is as it was.
        self.borrows.get().is_some_and(|b| *b)
    }
}

/// How many textures there are on `part`.
fn many_of(part: Option<&Part>) -> usize {
    part.map_or(0, |p| p.textures.len())
}

/// The page of the things in `all`, called `title`.
fn wearing(all: &Option<Arc<Vec<ItemId>>>, title: &str) -> Page {
    Page::of(Among {
        title: title.to_owned(),
        items: all.as_ref().map(|a| a.to_vec()).unwrap_or_default(),
        fields: vec![CLOTHING.to_owned()],
        ..Among::default()
    })
}

/// What the file of the look `lay` is in says with the texture `new` laid where that says: on each
/// of those bodies whose part has the texture it has there.
pub(crate) fn laid(now: &Now<'_>, lay: &Lay, new: &Named) -> Result<String, String> {
    let art = now.picture.art();
    let own = art.named(&lay.place, &lay.name);
    let own = own.ok_or("The look isn't there any more.")?;
    let given = now.shapes.borrow_mut().given(now).ok().flatten();
    let given = given.ok_or("The game's files aren't there yet.")?;
    let names = Names::of(&now.view(), own.place.pack);
    let like = edit::said(Some(&own.text), &own.name).and_then(|s| s.like);
    let worn = Worn {
        names: &names,
        text: &own.text,
        name: &own.name,
        like,
    };
    let mut text = own.text.to_string();
    let mut any = false;
    for part in std::iter::once(lay.part).chain(lay.parts.iter().copied()) {
        let mut all: Vec<(u32, Option<PartChange>)> = Vec::new();
        let here = std::iter::once((lay.setup, lay.old));
        for (setup, old) in here.chain(lay.others.iter().copied()) {
            let Some(put) = worn.puts(&given, setup, part) else {
                continue;
            };
            if part::textures(&given, &put).iter().any(|t| t.0 == old) {
                let wears = part::wears(&names, &put);
                all.push((
                    setup,
                    Some(part::relaid(wears, &names.called(TEXTURE, old), new)),
                ));
            }
        }
        any |= !all.is_empty();
        let new = part::changed(&names, (&text, &own.name), part, &all)?;
        text = new.ok_or("nothing would be left of it")?;
    }
    match any {
        true => Ok(text),
        false => Err("This part doesn't have that texture any more.".to_owned()),
    }
}

/// Has the file of `own` say `new`; whether there was something to say.
pub(crate) fn writes(now: &Now<'_>, own: &Own, new: Result<Option<String>, String>) -> bool {
    match new {
        Ok(new) if new.as_deref() == Some(&*own.text) => false,
        Ok(new) => {
            now.order(Order::Do(own.change(&now.view(), new)), false);
            true
        }
        Err(why) => {
            now.wish(Wish::Warn(why));
            false
        }
    }
}

/// Does `act`, or says why it can't be.
fn does(now: &Now<'_>, act: Result<Act, String>) {
    match act {
        Ok(act) => now.order(Order::Do(act), false),
        Err(why) => now.wish(Wish::Warn(why)),
    }
}

/// What a new look starts as.
#[derive(Clone, Copy)]
enum From<'a> {
    /// A copy of the game's look of that number.
    Table(u32),
    /// The model of that number as it is, which has these parts.
    Body(u32, &'a [u32]),
}

/// A new look that starts as `from`, called `called`, for each of `who`.
fn copy(now: &Now<'_>, called: &str, from: From<'_>, who: &[ItemId]) -> Result<Act, String> {
    let (view, at) = (now.view(), now.at);
    let new = New::called(&view, (at, None), called)?;
    let (id, numbers) = new.number(&view, at, Sort::Look)?;
    let text = match from {
        From::Table(table) => edit::copy(None, &new.name, table)?,
        From::Body(setup, parts) => {
            // One of a person's own goes by its name.
            let names = Names::at_home(&view, at);
            let parts = parts.iter().map(|id| names.called(MESH, *id));
            let parts: Vec<(u32, Named)> = (0..).zip(parts).collect();
            edit::start(None, &new.name, &names.called(BODY, setup), &parts)?
        }
    };
    let text = edit::call(text.as_deref(), "clothing", &new.name, called)?;
    let mut all = vec![What::File {
        path: new.path,
        was: None,
        now: text.map(Says::Text),
        numbers,
        borrowed: Borrows::new(),
    }];
    for item in who {
        let Some(thing) = now.look(*item) else {
            continue;
        };
        let turn = now
            .picture
            .turn(&thing, CLOTHING, Some(i64::from(id).into()));
        let mut fields: Vec<Turn> = turn.into_iter().collect();
        if let From::Body(..) = from {
            // Without it no color it gets later is seen on the thing.
            fields.extend(colors::under(now, &thing));
        }
        if !fields.is_empty() {
            let item = thing.own.clone();
            all.push(What::Set { item, fields });
        }
    }
    Ok(Act {
        month: now.world.annals.layers[at].id.clone(),
        title: format!("New look: {called}"),
        what: What::Several(all),
        ..Act::default()
    })
}

/// A line with colors before its words. `of`: what it is called, whether it is changed, and whether
/// it is taken out.
fn row(
    ui: &mut Ui,
    (words, changed, out): (&str, bool, bool),
    colors: &[[u8; 3]],
    on: bool,
) -> egui::Response {
    let look = Look::of(ui);
    let size = vec2(ui.available_width(), ROW);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, words));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let ground = match (on, r.hovered()) {
        (true, _) => Some(look.select),
        (false, true) => Some(look.hover),
        _ => None,
    };
    let painter = ui.painter();
    if let Some(ground) = ground {
        painter.rect_filled(rect, CornerRadius::same(theme::ROUND), ground);
    }
    draw::keys_at(ui, &r);
    let middle = rect.center().y;
    let mut x = rect.min.x + 6.0;
    for [r, g, b] in colors.iter().take(SWATCHES) {
        let at = Rect::from_min_size(pos2(x, middle - SWATCH / 2.0), vec2(SWATCH, SWATCH));
        painter.rect_filled(at, CornerRadius::same(2), Color32::from_rgb(*r, *g, *b));
        x += SWATCH + 1.0;
    }
    let ink = match () {
        () if out => look.faint,
        () if changed => look.changed.ink,
        () => look.text,
    };
    let words = match out {
        true => format!("{words} (removed)"),
        false => words.to_owned(),
    };
    let font = if on { theme::bold() } else { theme::text() };
    let text = painter.layout_no_wrap(words, font, ink);
    let at = pos2(x + 6.0, middle - text.size().y / 2.0);
    painter.galley(at, text, ink);
    r
}

/// The line of a part: what it looks like, and what it is called.
fn part_row(ui: &mut Ui, p: &Part, image: Option<Image>, on: bool) -> egui::Response {
    let words = match p.bare {
        true => format!("{} (removed)", p.name),
        false => p.name.clone(),
    };
    picture_row(ui, (&words, (p.changed, p.bare)), image, (on, PART))
}

/// A line with a picture before its `words`, which are of something that is changed, or gone.
fn picture_row(
    ui: &mut Ui,
    (words, (changed, gone)): (&str, (bool, bool)),
    image: Option<Image>,
    (on, high): (bool, f32),
) -> egui::Response {
    let look = Look::of(ui);
    let size = vec2(ui.available_width(), high);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, words));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let ground = match (on, r.hovered()) {
        (true, _) => Some(look.select),
        (false, true) => Some(look.hover),
        _ => None,
    };
    if let Some(ground) = ground {
        let round = CornerRadius::same(theme::ROUND);
        ui.painter().rect_filled(rect, round, ground);
    }
    draw::keys_at(ui, &r);
    let side = high - 6.0;
    let at = pos2(rect.min.x + 6.0, rect.min.y + 3.0);
    if let Some(image) = image {
        image.paint(ui.painter(), Rect::from_min_size(at, vec2(side, side)));
    }
    let ink = match () {
        () if gone => look.faint,
        () if changed => look.changed.ink,
        () => look.text,
    };
    let font = if on { theme::bold() } else { theme::text() };
    let text = ui.painter().layout_no_wrap(words.to_owned(), font, ink);
    let y = rect.center().y - text.size().y / 2.0;
    ui.painter().galley(pos2(at.x + side + 8.0, y), text, ink);
    r
}

/// Says why there are no files to see a look with, and what can be done about it.
pub(super) fn says(ui: &mut Ui, now: &Now<'_>, said: &Said) {
    ui.horizontal_wrapped(|ui| {
        draw::weak(ui, said.words.as_str());
        if let Some(act) = said.act {
            if draw::link(ui, act.words()).clicked() {
                act.does(now, now.at);
            }
        }
    });
}

/// Links beside each other, as many in a line as there is room for, each line beginning where the
/// names of fields do.
fn links<T>(ui: &mut Ui, all: impl FnOnce(&mut Ui) -> T) -> T {
    let rect = ui.available_rect_before_wrap();
    let mut inner =
        ui.new_child(egui::UiBuilder::new().max_rect(rect.with_min_x(rect.min.x + LINE)));
    let out = inner.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        all(ui)
    });
    ui.advance_cursor_after_rect(out.response.rect);
    out.inner
}
