//! Another model, clothing, color or shade for a thing, chosen from pictures of the thing with it.
//!
//! Models and clothing come as icons do: those that things of the same type have in the month
//! first, then those of others, last what the files have besides. Of clothing there is only what
//! fits the model. Colors are those the clothing has, shades those at which it looks different.

use std::sync::Arc;

use dereth_artwork::symbol::Kind;
use egui::Context;
use lyceum_annals::{ItemId, ValueId, What};
use lyceum_looks::Body;
use lyceum_widgets::sheet::{Group, Pictured, Sheet, SheetState};

use super::{hash, Shape, CLOTHING, COLOR, MODEL, SHADE};
use crate::art::Sort;
use crate::doer::Picture;
use crate::icons::choose::{All, Found, One};
use crate::job::Slot;
use crate::page::{borrow, Page};
use crate::panel::{Now, Wish};
use crate::thing::value;

/// The side of a picture, in pixels.
const SIDE: u32 = 128;

/// All there are, for a shape by its number: each with the value it is, by its place.
#[derive(Debug, Default)]
struct Offers {
    all: All,
    /// Of shades, each: what is written, and from where to where it looks the same.
    shades: Vec<(f64, (f64, f64))>,
}

/// Someone chooses how a thing looks, in its field `field`.
pub(crate) struct Choose {
    item: ItemId,
    field: String,
    state: SheetState,
    all: Slot<u64, Arc<Offers>>,
    found: Slot<(u64, String), Found>,
}

impl std::fmt::Debug for Choose {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Choose")
            .field("item", &self.item)
            .field("field", &self.field)
            .finish_non_exhaustive()
    }
}

/// `shape` with the choice `id` in its field `field`; of a shade that is the place of one of
/// `offers`.
fn with(shape: &Shape, field: &str, id: u32, offers: &Offers) -> Option<Body> {
    let mut rows = shape.rows.clone();
    let look = &mut rows.of.look;
    match field {
        MODEL => look.setup = Some(id),
        CLOTHING => look.clothing_base = Some(id),
        COLOR => look.palette_template = i32::try_from(id).ok(),
        _ => look.shade = offers.shades.get(id as usize).map(|s| s.0),
    }
    shape.given.body(&rows)
}

impl Choose {
    pub fn new(item: ItemId, field: String) -> Self {
        let mut state = SheetState::default();
        state.open();
        Self {
            item,
            field,
            state,
            all: Slot::default(),
            found: Slot::default(),
        }
    }

    /// Shows them, and gives the thing the one that is chosen. Whether the sheet stays open.
    pub fn show(&mut self, ctx: &Context, now: &Now<'_>) -> bool {
        let Some(thing) = now.look(self.item).filter(|t| t.can_edit()) else {
            return false;
        };
        // It is said in the form why there is nothing to see.
        let Ok(shape) = now.shapes.borrow_mut().shape(now, &thing) else {
            return false;
        };
        let of = shape.as_ref().map_or(0, |s| s.n);
        let view = now.view();
        let own = view.name_id("type").and_then(|n| thing.state.get(n));
        let own = own.map(|h| h.value);
        if let Some(shape) = shape.clone() {
            let (picture, at) = (Arc::clone(now.picture), now.at);
            let (kind, field) = (thing.kind, self.field.clone());
            self.all.want(now.jobs, &of, move || {
                Arc::new(Offers::of(&picture, &shape, (kind, own), &field, at))
            });
        }
        let key = (of, self.state.typed().to_owned());
        let offers = self.all.get().filter(|_| self.all.has(&of)).cloned();
        if let Some(offers) = offers.clone() {
            let typed = key.1.clone();
            (self.found).want(now.jobs, &key, move || Found::of(&offers.all, &typed));
        }
        let nothing = Found::default();
        let found = self.found.get().filter(|_| offers.is_some());
        let found = found.unwrap_or(&nothing);
        let offers = offers.unwrap_or_default();
        let groups: Vec<Group<'_>> = (found.groups.iter().zip(&offers.all.groups))
            .map(|(n, title)| Group::new(title.as_str(), *n))
            .collect();
        let one = |i: usize| offers.all.ones.get(found.ones.get(i)?.0);
        let v = value(&view, &thing.state, &self.field);
        let is = |o: &One| match self.field.as_str() {
            SHADE => {
                let run = offers.shades.get(o.id as usize).map(|s| s.1);
                let v = v.and_then(|v| v.number());
                (run.zip(v)).is_some_and(|((from, to), v)| from <= v && v <= to)
            }
            _ => v.and_then(|v| v.int()) == Some(o.id.into()),
        };
        let words = &now.picture.words;
        let title = words.field(&view, thing.kind, &self.field, now.at);
        let (by, empty) = match self.field.as_str() {
            MODEL => ("content name or model ID", "No models found"),
            CLOTHING => ("content name or clothing ID", "No clothing found"),
            COLOR => ("name", "No colors found"),
            _ => ("value", "No shades found"),
        };
        let asks = format!("{title}: search by {by}");
        let lends = matches!(self.field.as_str(), MODEL | CLOTHING) && borrow::can(now, &thing);
        let sheet = Sheet::new(&groups)
            .large()
            .asks(&asks)
            .empty(empty)
            .now((0..found.ones.len()).find(|i| one(*i).is_some_and(is)))
            .busy(!self.found.has(&key))
            .more(lends.then_some("From Another Month…"));
        let chosen = sheet.show(ctx, &mut self.state, |i| {
            let (Some(one), Some(shape)) = (one(i), &shape) else {
                return Pictured::default();
            };
            let key = hash(&(of, &self.field, one.id));
            let body = {
                let (shape, field) = (Arc::clone(shape), self.field.clone());
                let (id, offers) = (one.id, Arc::clone(&offers));
                move || with(&shape, &field, id, &offers)
            };
            let image = now.shapes.borrow_mut().small((key, SIDE), body);
            let by_number = matches!(self.field.as_str(), MODEL | CLOTHING);
            Pictured {
                image: image.unwrap_or_default(),
                name: one.says(found.ones[i].1),
                note: match self.field.as_str() {
                    COLOR => one.id.to_string().into(),
                    _ if by_number => format!("0x{:08X}", one.id).into(),
                    _ => "".into(),
                },
            }
        });
        if self.state.takes_more() {
            now.wish(Wish::Open(Page::Borrow(self.item)));
        }
        if let Some(one) = chosen.and_then(one) {
            let v = match self.field.as_str() {
                SHADE => offers.shades.get(one.id as usize).map(|s| s.0.into()),
                _ => Some(toml::Value::Integer(one.id.into())),
            };
            if let Some(turn) = now.picture.turn(&thing, &self.field, v) {
                let (item, fields) = (thing.own.clone(), vec![turn]);
                now.act(What::Set { item, fields }, false);
            }
        }
        self.state.is_open()
    }
}

impl Offers {
    /// Those for the field `field` of a thing of the kind `kind` and the type `own` that looks like
    /// `shape`, in the month at `at`.
    fn of(
        picture: &Picture,
        shape: &Shape,
        (kind, own): (u8, Option<ValueId>),
        field: &str,
        at: usize,
    ) -> Self {
        let (wardrobe, look) = (&shape.given.wardrobe, &shape.rows.of.look);
        let named = |title: &str, ones: Vec<(u32, String)>| {
            let one = |(id, name)| One {
                id,
                group: 0,
                users: vec![name],
            };
            All {
                ones: ones.into_iter().map(one).collect(),
                groups: [title, "", "", ""].map(str::to_owned),
            }
        };
        match field {
            MODEL => {
                let mut all = All::of(picture, &wardrobe.setups(), (kind, own), field, at);
                all.ones.retain(|o| wardrobe.has(o.id));
                all.own_first(picture.art().offers(Sort::Model, Kind::Setup));
                Self {
                    all,
                    ..Self::default()
                }
            }
            CLOTHING => {
                let fits = wardrobe.dressing(look.setup.unwrap_or(0));
                let mut all = All::of(picture, fits, (kind, own), field, at);
                all.ones.retain(|o| fits.contains(&o.id));
                all.own_first(picture.art().offers(Sort::Look, Kind::Clothing));
                Self {
                    all,
                    ..Self::default()
                }
            }
            COLOR => {
                let schemes = look.clothing_base.map(|t| wardrobe.schemes(t));
                let words = &picture.world.annals.schema.meaning;
                let words = words.enums_of(kind, field).next().map(|e| e.1);
                let word = |id: u32| words.map_or_else(|| id.to_string(), |e| e.word(id.into()));
                let ones = schemes.into_iter().flatten().map(|id| (id, word(id)));
                Self {
                    all: named("Colors of this clothing", ones.collect()),
                    ..Self::default()
                }
            }
            _ => {
                let runs = wardrobe.shades(&shape.rows.of);
                // The middle of each, with two digits.
                let middle = |(a, b): (f64, f64)| ((a + b) * 50.0).round() / 100.0;
                let shades: Vec<_> = runs.into_iter().map(|run| (middle(run), run)).collect();
                let word = |s: &(f64, (f64, f64))| format!("{:.2}", s.0);
                let ones = (0..).zip(shades.iter().map(word)).collect();
                Self {
                    all: named("Shades of this color", ones),
                    shades,
                }
            }
        }
    }
}
