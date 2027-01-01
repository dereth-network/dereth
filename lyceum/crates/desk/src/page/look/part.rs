//! What a look of the world's own puts on a part of a body: taken from another look there is, and
//! chosen by how it looks on that body.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dereth_assets::motion::{ObjectEffect, TextureEffect};
use dereth_primitives::DataId;
use dereth_rules::appearance::LookFiles as _;
use egui::Context;
use lyceum_annals::brought::Place;
use lyceum_foundry::clothing_edit::{self as edit, Named, PartChange};
use lyceum_looks::start::{self, Colors};
use lyceum_widgets::sheet::{Group, Pictured, Sheet, SheetState};
use lyceum_widgets::Image;

use super::{hash, writes, Lay, MESH, TEXTURE};
use crate::art::{Names, Sort};
use crate::doer::Picture;
use crate::icons::choose::{All, Found, One};
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::shape::{Given, CLOTHING};

/// The side of a picture, in pixels.
const SIDE: u32 = 128;

/// A part of a body, of a look of the world's own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spot {
    pub place: Place,
    pub name: String,
    /// The bodies that get the same as the one it is seen on.
    pub others: Vec<u32>,
    pub part: u32,
    /// What a person calls the part.
    pub called: String,
    /// The body it is seen on, and in which colors.
    pub colors: Colors,
    /// What is there now.
    pub now: Option<ObjectEffect>,
}

/// All there are for a spot: each with the looks that have it, and what it puts there.
#[derive(Debug, Default)]
struct Offers {
    all: All,
    puts: Vec<(ObjectEffect, u32)>,
}

/// Someone chooses what goes on a part.
pub struct Choose {
    of: Spot,
    /// The texture of its model that another is chosen for; else it is for the part itself.
    texture: Option<Lay>,
    state: SheetState,
    all: Slot<(u32, u64, usize), Arc<Offers>>,
    found: Slot<(u32, String), Found>,
}

impl std::fmt::Debug for Choose {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Choose")
            .field("of", &self.of)
            .finish_non_exhaustive()
    }
}

/// How high the line of a texture is.
pub(super) const ACROSS: f32 = 32.0;

/// How high `n` of them are.
#[allow(clippy::cast_precision_loss)] // a few lines
pub(super) fn across(n: usize) -> f32 {
    n as f32 * ACROSS
}

/// The textures of the model that `put` puts on a part, each with the one it has in its place.
pub(super) fn textures(given: &Given, put: &ObjectEffect) -> Vec<(u32, u32)> {
    let all = start::textures(given.wardrobe.store(), put.object_id.0);
    let now = |old| (old, start::laid(put, old));
    all.into_iter().map(now).collect()
}

/// `change` with the texture `new` laid in the place of `old`.
pub(super) fn relaid(change: PartChange, old: &Named, new: &Named) -> PartChange {
    let PartChange::Wears(model, mut laid) = change else {
        return change;
    };
    let is = |t: &(Named, Named)| t.0 == *old;
    let at = laid.iter().position(is);
    match (at, new == old) {
        // Its own one is what it has without anything said.
        (Some(i), true) => drop(laid.remove(i)),
        (None, true) => {}
        (Some(i), false) => laid[i].1 = new.clone(),
        (None, false) => laid.push((old.clone(), new.clone())),
    }
    PartChange::Wears(model, laid)
}

/// What the look `table` puts on part `part` of the body `setup`.
pub(super) fn put(given: &Given, table: u32, setup: u32, part: u32) -> Option<ObjectEffect> {
    let table = given.wardrobe.read(|files| files.clothing(table))?;
    let all = table.clothing_bases.get(&DataId(setup))?;
    all.iter().find(|e| e.part_num == part).cloned()
}

/// Stands for no look: what a body has by itself.
const BARE: u32 = 0;

/// What the body `setup` has as its part `part` with nothing on.
fn bare(given: &Given, setup: u32, part: u32) -> Option<ObjectEffect> {
    let all = given.wardrobe.read(|files| files.setup_parts(setup));
    let model = all.get(part as usize).filter(|id| **id != 0)?;
    Some(ObjectEffect {
        part_num: part,
        object_id: DataId(*model),
        texture_effects: Vec::new(),
    })
}

/// The same as a file says it that has these `names`.
pub(super) fn wears(names: &Names, e: &ObjectEffect) -> PartChange {
    let of = |id: DataId| names.called(TEXTURE, id.0);
    let laid = e.texture_effects.iter();
    let laid = laid.map(|t| (of(t.old_texture), of(t.new_texture)));
    PartChange::Wears(names.called(MESH, e.object_id.0), laid.collect())
}

impl Offers {
    /// Those other looks have for `spot`, in the month at `at`.
    fn of(picture: &Picture, given: &Given, spot: &Spot, at: usize) -> Self {
        let view = picture.view();
        let Some(kind) = kind(&view) else {
            return Self::default();
        };
        let fits = given.wardrobe.dressing(spot.colors.setup);
        let looks = All::of(picture, fits, (kind, None), CLOTHING, at);
        let mut out = Self::default();
        let mut known: BTreeMap<String, usize> = BTreeMap::new();
        // What the body has there by itself comes first: every body has it, also one that no other
        // look is for.
        if let Some(e) = bare(given, spot.colors.setup, spot.part) {
            known.insert(format!("{e:?}"), 0);
            out.all.ones.push(One {
                id: e.object_id.0,
                group: 0,
                users: vec!["Original part".to_owned()],
            });
            out.puts.push((e, BARE));
        }
        for look in looks.ones.into_iter().filter(|o| fits.contains(&o.id)) {
            let Some(e) = put(given, look.id, spot.colors.setup, spot.part) else {
                continue;
            };
            let same = format!("{e:?}");
            let i = *known.entry(same).or_insert_with(|| {
                out.all.ones.push(One {
                    id: e.object_id.0,
                    group: 2,
                    users: Vec::new(),
                });
                out.puts.push((e, look.id));
                out.puts.len() - 1
            });
            let one = &mut out.all.ones[i];
            if !look.users.is_empty() {
                one.group = one.group.min(1);
                one.users.extend(look.users);
            }
        }
        out.all.groups = ["Original", "Used by content", "Unused", ""].map(str::to_owned);
        out
    }
}

impl Offers {
    /// Those for the texture `old` of the model that is on `spot`: the world's own, those other
    /// looks lay there, whose parts these are, and all the rest.
    fn textures(self, picture: &Picture, given: &Given, spot: &Spot, old: u32) -> Self {
        let mut out = Self::default();
        out.all.groups =
            ["Artwork", "On this part in other looks", "All textures", ""].map(str::to_owned);
        let Some(put) = spot.now.as_ref() else {
            return out;
        };
        let mut known: BTreeMap<u32, usize> = BTreeMap::new();
        let mut add = |id: u32, group: usize, users: Vec<String>| {
            let i = *known.entry(id).or_insert_with(|| {
                let mut with = put.clone();
                let laid = &mut with.texture_effects;
                let (old, new) = (DataId(old), DataId(id));
                match laid.iter().position(|t| t.old_texture == old) {
                    Some(i) if old == new => drop(laid.remove(i)),
                    Some(i) => laid[i].new_texture = new,
                    None if old == new => {}
                    None => laid.push(TextureEffect {
                        old_texture: old,
                        new_texture: new,
                    }),
                }
                out.puts.push((with, 0));
                let users = Vec::new();
                out.all.ones.push(One { id, group, users });
                out.all.ones.len() - 1
            });
            // One of a person's own is known by what they call it.
            if out.all.ones[i].group > 0 || group == 0 {
                out.all.ones[i].users.extend(users);
            }
        };
        for own in picture.art().sorted(Sort::Texture) {
            if let Some(id) = own.id {
                add(id, 0, vec![own.title.clone()]);
            }
        }
        let others = self.all.ones.into_iter().zip(self.puts);
        for (one, (e, _)) in others.filter(|(_, (e, _))| e.object_id == put.object_id) {
            let of = textures(given, &e);
            if let Some((_, new)) = of.iter().find(|t| t.0 == old) {
                // The first that the original part is known by is no one's name.
                let by = one.users.into_iter().skip(usize::from(one.group == 0));
                add(*new, 1, by.collect());
            }
        }
        add(old, 1, Vec::new());
        for id in start::every_texture(given.wardrobe.store()) {
            add(id, 2, Vec::new());
        }
        out
    }
}

/// The kind of the things that have a look.
pub(crate) fn kind(view: &lyceum_annals::View<'_>) -> Option<u8> {
    let schema = &view.annals.schema;
    let kinds = (0..schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
    kinds.into_iter().find(|k| schema.can_have(*k, CLOTHING))
}

impl Choose {
    pub(crate) fn new(of: Spot, texture: Option<Lay>) -> Self {
        let mut state = SheetState::default();
        state.open();
        Self {
            of,
            texture,
            state,
            all: Slot::default(),
            found: Slot::default(),
        }
    }

    /// Shows them, and gives the part the one that is chosen. Whether the sheet stays open.
    pub fn show(&mut self, ctx: &Context, now: &Now<'_>) -> bool {
        let of = &self.of;
        let art = now.picture.art();
        let Some(own) = art.named(&of.place, &of.name) else {
            return false;
        };
        let Ok(given) = now.shapes.borrow_mut().given(now) else {
            return false;
        };
        let n = given.as_ref().map_or(0, |g| g.n);
        let all_of = (n, now.picture.revision, now.at);
        if let Some(given) = given.clone() {
            let (picture, spot, at) = (Arc::clone(now.picture), of.clone(), now.at);
            let texture = self.texture.as_ref().map(|l| l.old);
            self.all.want(now.jobs, &all_of, move || {
                let all = Offers::of(&picture, &given, &spot, at);
                Arc::new(match texture {
                    Some(old) => all.textures(&picture, &given, &spot, old),
                    None => all,
                })
            });
        }
        let key = (n, self.state.typed().to_owned());
        let offers = self.all.get().filter(|_| self.all.has(&all_of)).cloned();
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
        let asks = match &self.texture {
            Some(_) => format!("{}: search by name or texture ID", of.called),
            None => format!("{}: search by content name or model ID", of.called),
        };
        let is = |i: &usize| {
            let put = found.ones.get(*i).and_then(|f| offers.puts.get(f.0));
            put.map(|p| &p.0) == of.now.as_ref() && put.is_some()
        };
        let sheet = Sheet::new(&groups)
            .large()
            .asks(&asks)
            .empty(match &self.texture {
                Some(_) => "No textures found",
                None => "No parts found",
            })
            .now((0..found.ones.len()).find(is))
            .busy(!self.found.has(&key));
        let chosen = sheet.show(ctx, &mut self.state, |i| {
            let at = found.ones.get(i);
            let one = at.and_then(|f| Some((offers.all.ones.get(f.0)?, f)));
            let (Some((one, f)), Some(given)) = (one, &given) else {
                return Pictured::default();
            };
            let put = &offers.puts[f.0].0;
            let image = seen(now, given, of.colors, put);
            Pictured {
                image: image.unwrap_or_default(),
                name: match (&self.texture, one.users.is_empty()) {
                    (Some(_), true) => "Texture".into(),
                    _ => one.says(f.1),
                },
                note: format!("0x{:08X}", one.id).into(),
            }
        });
        let chosen = chosen.and_then(|i| offers.puts.get(found.ones.get(i)?.0));
        // The one that is there already is no change.
        let chosen = chosen.filter(|p| Some(&p.0) != of.now.as_ref());
        let names = || Names::of(&now.view(), own.place.pack);
        if let (Some((e, _)), Some(lay)) = (chosen, &self.texture) {
            let new = start::laid(e, lay.old);
            let text = super::laid(now, lay, &names().called(TEXTURE, new));
            writes(now, own, text.map(Some));
        } else if let (Some((e, table)), Some(given)) = (chosen, &given) {
            let names = names();
            // The other bodies get what the same look puts on them there: a model fits its own.
            let others = of.others.iter().filter_map(|s| {
                let e = match *table {
                    BARE => bare(given, *s, of.part),
                    table => put(given, table, *s, of.part),
                }?;
                Some((*s, Some(wears(&names, &e))))
            });
            let mut all = vec![(of.colors.setup, Some(wears(&names, e)))];
            all.extend(others);
            let text = changed(&names, (&own.text, &own.name), of.part, &all);
            writes(now, own, text);
        }
        self.state.is_open()
    }
}

/// `text` with each of `all`, a body and what goes on its part `part`; nothing leaves it as the
/// look it is a copy of has it.
pub(super) fn changed(
    names: &Names,
    (text, name): (&str, &str),
    part: u32,
    all: &[(u32, Option<PartChange>)],
) -> Result<Option<String>, String> {
    let mut out = Some(text.to_owned());
    for (setup, change) in all {
        let body = names.called(super::BODY, *setup);
        out = edit::set_part(out.as_deref(), name, &body, part, change.as_ref())?;
    }
    Ok(out)
}

/// The picture of what `put` puts on a body, in these colors.
pub(super) fn seen(
    now: &Now<'_>,
    given: &Arc<Given>,
    colors: Colors,
    put: &ObjectEffect,
) -> Option<Image> {
    let key = hash(&("part", given.n, format!("{colors:?} {put:?}")));
    let (given, put) = (Arc::clone(given), put.clone());
    let body = move || {
        let with = |files: &_| start::with_part(files, colors, &put);
        Some(given.wardrobe.read(with))
    };
    now.shapes.borrow_mut().small((key, SIDE), body)
}

/// Someone goes to choose what is on `spot`.
pub(super) fn choose(now: &Now<'_>, spot: Spot) {
    now.wish(Wish::Part(Box::new(Choose::new(spot, None))));
}

/// The same for a texture of the model that is there, which is laid as `lay` says.
pub(super) fn choose_texture(now: &Now<'_>, spot: Spot, lay: Lay) {
    now.wish(Wish::Part(Box::new(Choose::new(spot, Some(lay)))));
}

/// The parts of the body `setup` that can have something on them, but for those in `had`.
pub(in crate::page) fn free(
    files: &lyceum_looks::DatFiles,
    setup: u32,
    had: &BTreeSet<u32>,
) -> Vec<(u32, Option<&'static str>)> {
    let most = u32::try_from(files.setup_parts(setup).len()).unwrap_or(0);
    let people = start::part(files, setup, 0).is_some();
    let all = (0..most).filter(|n| !had.contains(n));
    let all = all.map(|n| (n, start::part(files, setup, n)));
    // The places of a person's body past the last with a name are no parts of it.
    all.filter(|p| p.1.is_some() || !people).collect()
}
