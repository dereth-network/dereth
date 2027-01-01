//! Another picture for a field, chosen from all there are by how they look.
//!
//! First come those that things of the same type have in the month, the ones most have first, then
//! those of all other things, and last what the files have besides. A few letters find the pictures
//! of the things with such a name, and digits those with such a number. A person's own icons come
//! before all others, and below them is a way to bring in one more.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_artwork::symbol::Kind;
use egui::Context;
use lyceum_annals::tell::number;
use lyceum_annals::{ItemId, NameId, Read, State, ValueId, What};
use lyceum_foundry::clothing_edit as edit;
use lyceum_widgets::find::Words;
use lyceum_widgets::sheet::{Group, Pictured, Sheet, SheetState};

use super::source::Source;
use super::{Looks, Parts, ICON, OVER, UNDER};
use crate::art::{Names, Sort};
use crate::doer::Picture;
use crate::job::Slot;
use crate::page::look::{self, part};
use crate::page::{Colored, IconFor, Page};
use crate::panel::{Now, Wish};
use crate::thing::value;

/// How a number is begun when it is typed, and with how many digits it is one.
const HEX: &str = "0x";
const DIGITS: usize = 3;

/// A picture to choose, and the things that have it.
#[derive(Debug)]
pub(crate) struct One {
    pub id: u32,
    /// Which of the groups it is in.
    pub group: usize,
    pub users: Vec<String>,
}

/// All of them, and what the groups are.
#[derive(Debug, Default)]
pub(crate) struct All {
    pub ones: Vec<One>,
    pub groups: [String; 4],
}

/// Those that what is typed finds: each by its place, with the name that fits.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub ones: Vec<(usize, Option<usize>)>,
    pub groups: [usize; 4],
}

/// Which pictures there are, for a thing in a picture of the world and a month, with files that
/// have a number.
type Of = (u64, usize, u32);

/// What a picture is chosen for.
#[derive(Clone, Debug)]
enum Gets {
    /// This field of a thing.
    Thing(ItemId, String),
    /// Items in these colors of a look, which have this one.
    Look(Colored, u32),
}

/// Someone chooses a picture for a field of a thing, or for colors of a look.
pub struct Choose {
    gets: Gets,
    state: SheetState,
    all: Slot<Of, Arc<All>>,
    found: Slot<(Of, String), Found>,
}

impl std::fmt::Debug for Choose {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Choose")
            .field("gets", &self.gets)
            .finish_non_exhaustive()
    }
}

impl Choose {
    /// One for the field `field` of `item`.
    pub(crate) fn new(item: ItemId, field: String) -> Self {
        Self::of(Gets::Thing(item, field))
    }

    /// One for the icon of what has the colors `of` a look, which is `now`.
    pub(crate) fn of_look(of: Colored, now: u32) -> Self {
        Self::of(Gets::Look(of, now))
    }

    fn of(gets: Gets) -> Self {
        let mut state = SheetState::default();
        state.open();
        Self {
            gets,
            state,
            all: Slot::default(),
            found: Slot::default(),
        }
    }

    /// Shows them, and gives the one that is chosen to what it is for. Whether the sheet stays open.
    pub(crate) fn show(&mut self, ctx: &Context, now: &Now<'_>) -> bool {
        let gets = self.gets.clone();
        let (thing, own) = match &gets {
            Gets::Thing(item, _) => (now.look(*item).filter(|t| t.can_edit()), None),
            Gets::Look(of, _) => (None, now.picture.art().named(&of.place, &of.name)),
        };
        if thing.is_none() && own.is_none() {
            return false;
        }
        let field = match &gets {
            Gets::Thing(_, field) => field.clone(),
            Gets::Look(..) => ICON.to_owned(),
        };
        let (source, of) = {
            let icons = now.icons.borrow();
            (icons.source(), icons.of)
        };
        let of = (now.picture.revision, now.at, of);
        let (picture, at) = (Arc::clone(now.picture), now.at);
        // What it is for, among its like.
        let like = thing.as_ref().map(|thing| {
            let sort = now.view().name_id("type").and_then(|n| thing.state.get(n));
            (thing.kind, sort.map(|h| h.value))
        });
        let asked = field.clone();
        self.all.want(now.jobs, &of, move || {
            // A face's parts have no size that tells them from any other picture.
            let is_icon = super::is_icon(&asked);
            let icons = source.as_deref().filter(|_| is_icon);
            let rest = icons.map_or(&[][..], Source::icons);
            let mut all = match like {
                Some(like) => All::of(&picture, rest, like, &asked, at),
                None => All::for_look(&picture, rest, at),
            };
            if is_icon {
                all.own_first(picture.art().offers(Sort::Icon, Kind::RenderSurface));
            }
            Arc::new(all)
        });
        let typed = self.state.typed().to_owned();
        let key = (of, typed);
        if let Some(all) = self.all.get().filter(|_| self.all.has(&of)) {
            let (all, typed) = (Arc::clone(all), key.1.clone());
            self.found
                .want(now.jobs, &key, move || Found::of(&all, &typed));
        }
        let view = now.view();
        let (is, title) = match (&gets, &thing) {
            (Gets::Look(_, is), _) => (*is, "Icon".into()),
            (_, Some(thing)) => {
                let is = super::whole(value(&view, &thing.state, &field));
                let words = &now.picture.words;
                (is, words.field(&view, thing.kind, &field, now.at))
            }
            _ => return false,
        };
        let nothing = Found::default();
        let found = self.found.get().unwrap_or(&nothing);
        let all = self.all.get().map_or(&[][..], |a| &a.ones);
        let titles = self.all.get().map(|a| &a.groups);
        let groups: Vec<Group<'_>> = (found.groups.iter().enumerate())
            .map(|(g, n)| Group::new(titles.map_or("", |t| t[g].as_str()), *n))
            .collect();
        let of = |i: usize| all.get(found.ones.get(i)?.0);
        let parts = thing.as_ref().map(|t| Parts::of(&view, &t.state));
        let asks = format!("{title}: search by content name or icon ID");
        let brings = super::is_icon(&field) && look::why_not(now).is_none();
        let sheet = Sheet::new(&groups)
            .asks(&asks)
            .empty("No icons found")
            .now((0..found.ones.len()).find(|i| of(*i).is_some_and(|o| o.id == is)))
            .busy(!self.found.has(&key))
            .more(brings.then_some("Import Icon…"));
        let chosen = sheet.show(ctx, &mut self.state, |i| {
            let Some(one) = of(i) else {
                return Pictured::default();
            };
            let seen = match parts {
                Some(parts) => with(parts, &field, one.id),
                None => Looks::Picture(one.id),
            };
            Pictured {
                image: now.icon(seen).unwrap_or_default(),
                name: one.says(found.ones[i].1),
                note: format!("0x{:08X}", one.id).into(),
            }
        });
        if self.state.takes_more() {
            let what = match &gets {
                Gets::Thing(item, field) => IconFor::Thing(*item, field.clone()),
                Gets::Look(of, _) => IconFor::Look(of.clone()),
            };
            now.wish(Wish::Open(Page::Icon(None, Some(what))));
        }
        match (chosen.and_then(of), &gets, &thing, own) {
            (Some(one), Gets::Thing(..), Some(thing), _) => {
                let v = Some(toml::Value::Integer(one.id.into()));
                if let Some(turn) = now.picture.turn(thing, &field, v) {
                    let (item, fields) = (thing.own.clone(), vec![turn]);
                    now.act(What::Set { item, fields }, false);
                }
            }
            (Some(one), Gets::Look(of, _), _, Some(own)) => {
                let names = Names::of(&view, of.place.pack);
                let icon = names.called(Kind::RenderSurface.name(), one.id);
                let text = Some(&*own.text);
                let new = edit::set_icon(text, &own.name, &of.schemes, Some(&icon));
                look::writes(now, own, new);
            }
            _ => {}
        }
        self.state.is_open()
    }
}

/// What a thing's icon looks like when its field `field` is `id`.
fn with(parts: Parts, field: &str, id: u32) -> Looks {
    match field {
        ICON => Looks::Thing(Parts { icon: id, ..parts }),
        OVER if parts.icon != 0 => Looks::Thing(Parts { over: id, ..parts }),
        UNDER if parts.icon != 0 => Looks::Thing(Parts { under: id, ..parts }),
        _ => Looks::Picture(id),
    }
}

impl One {
    /// Which things have it: the one it was found by first.
    pub fn says(&self, by: Option<usize>) -> Cow<'_, str> {
        let Some(name) = self.users.get(by.unwrap_or(0)) else {
            return "Unused".into();
        };
        match self.users.len() - 1 {
            0 => name.into(),
            1 => format!("{name} and 1 more").into(),
            n => format!("{name} and {} more", number(n)).into(),
        }
    }
}

impl All {
    /// The pictures for the field `field` of a thing of the kind `kind` and the type `own`, in the
    /// month at `at`: what things there have in it, and those of `rest` that none has.
    pub fn of(
        picture: &Picture,
        rest: &[u32],
        (kind, own): (u8, Option<ValueId>),
        field: &str,
        at: usize,
    ) -> Self {
        let view = picture.view();
        let (name, sort): (Option<NameId>, _) = (view.name_id(field), view.name_id("type"));
        let mut items = view.annals.of_kind(kind).to_vec();
        items.extend(
            view.draft
                .made(view.annals)
                .filter(|i| view.kind_of(*i) == kind),
        );
        let have = view.at(&items, at, |item, state: &State| {
            let id = super::whole(Some(view.value(state.get(name?)?.value)));
            let of = state.get(sort?).map(|h| h.value);
            let same = match (own, of) {
                (Some(a), Some(b)) => view.same(a, b),
                (a, b) => a.is_none() && b.is_none(),
            };
            (id != 0).then_some((id, same, item))
        });
        // Of each its things, those of the type first.
        let mut users: BTreeMap<u32, [Vec<ItemId>; 2]> = BTreeMap::new();
        for (id, same, item) in have {
            users.entry(id).or_default()[usize::from(!same)].push(item);
        }
        let mut ones: Vec<One> = Vec::new();
        for (id, [same, others]) in &users {
            let title = |i: &ItemId| picture.words.title(&view, *i, at);
            ones.push(One {
                id: *id,
                group: usize::from(same.is_empty()),
                users: same.iter().chain(others).map(title).collect(),
            });
        }
        let many = |o: &One| {
            let of = &users[&o.id];
            if o.group == 0 {
                of[0].len()
            } else {
                of[1].len()
            }
        };
        ones.sort_by_key(|o| (o.group, std::cmp::Reverse(many(o)), o.id));
        let unused = rest.iter().filter(|id| !users.contains_key(id));
        ones.extend(unused.map(|id| One {
            id: *id,
            group: 2,
            users: Vec::new(),
        }));
        let own = own.map(|v| {
            let spot = lyceum_annals::words::Spot::whole(kind, "type");
            let row = |_: &str| None;
            picture
                .words
                .shown(&view, spot, view.value(v), &row, at)
                .text
        });
        let groups = [
            own.map_or_else(
                || "Used by this type".to_owned(),
                |own| format!("Used by type {own}"),
            ),
            "Used by other types".to_owned(),
            "Unused".to_owned(),
            String::new(),
        ];
        Self { ones, groups }
    }

    /// The icons for the colors of a look, in the month at `at`: those that things there have, and
    /// those of `rest` that none has.
    fn for_look(picture: &Picture, rest: &[u32], at: usize) -> Self {
        let Some(kind) = part::kind(&picture.view()) else {
            return Self::default();
        };
        let mut out = Self::of(picture, rest, (kind, None), ICON, at);
        for one in &mut out.ones {
            one.group = one.group.max(1);
        }
        "Used by content".clone_into(&mut out.groups[1]);
        out.ones
            .sort_by_key(|o| (o.group, std::cmp::Reverse(o.users.len()), o.id));
        out
    }

    /// Puts those of a person's own before all others, each by what they call it.
    pub fn own_first<'a>(&mut self, own: impl Iterator<Item = (u32, &'a str)>) {
        let own: BTreeMap<u32, &str> = own.collect();
        if own.is_empty() {
            return;
        }
        self.groups.rotate_right(1);
        "Artwork".clone_into(&mut self.groups[0]);
        for one in &mut self.ones {
            one.group += 1;
            if let Some(title) = own.get(&one.id) {
                one.group = 0;
                one.users.insert(0, (*title).to_owned());
            }
        }
        self.ones.sort_by_key(|o| o.group);
    }
}

impl Found {
    /// Those of `all` that `typed` finds: in their groups, the nearest name first.
    pub fn of(all: &All, typed: &str) -> Self {
        let words = Words::new(typed);
        let digits = typed.trim().to_ascii_lowercase();
        let digits = digits.strip_prefix(HEX).unwrap_or(&digits).to_owned();
        let is_number = digits.len() >= DIGITS && digits.bytes().all(|b| b.is_ascii_hexdigit());
        let mut near: Vec<(usize, u32, usize, Option<usize>)> = Vec::new();
        for (i, one) in all.ones.iter().enumerate() {
            if words.is_empty() {
                near.push((one.group, 0, i, None));
                continue;
            }
            let far = one.users.iter().enumerate();
            let far = far.filter_map(|(n, name)| Some((words.distance(name)?, n)));
            let by = far.min();
            if is_number && format!("{:08x}", one.id).contains(&digits) {
                near.push((one.group, 0, i, by.map(|b| b.1)));
            } else if let Some((far, n)) = by {
                near.push((one.group, far, i, Some(n)));
            }
        }
        near.sort_unstable();
        let mut groups = [0; 4];
        for n in &near {
            groups[n.0] += 1;
        }
        Self {
            ones: near.into_iter().map(|n| (n.2, n.3)).collect(),
            groups,
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how the world editor finds a picture)
    use super::*;

    fn all() -> All {
        let one = |id, group, users: &[&str]| One {
            id,
            group,
            users: users.iter().map(|u| (*u).to_owned()).collect(),
        };
        All {
            ones: vec![
                one(0x0600_1111, 0, &["Copper Axe", "Battle Axe", "Fire Axe"]),
                one(0x0600_2222, 0, &["Iron Sword"]),
                one(0x0600_3333, 1, &["Axe Rack"]),
                one(0x0600_1114, 2, &[]),
            ],
            groups: Default::default(),
        }
    }

    fn found(typed: &str) -> (Vec<(u32, String)>, [usize; 4]) {
        let all = all();
        let f = Found::of(&all, typed);
        let of = |(i, by): &(usize, Option<usize>)| {
            let one = &all.ones[*i];
            (one.id & 0xFFFF, one.says(*by).into_owned())
        };
        (f.ones.iter().map(of).collect(), f.groups)
    }

    #[test]
    fn a_picture_is_found_by_any_thing_that_has_it_and_says_which() {
        let (ones, groups) = found("");
        assert_eq!(ones.len(), 4);
        assert_eq!(groups, [2, 1, 1, 0]);
        assert_eq!(ones[0], (0x1111, "Copper Axe and 2 more".to_owned()));
        assert_eq!(ones[3], (0x1114, "Unused".to_owned()));
        let (ones, groups) = found("fire");
        assert_eq!(ones, [(0x1111, "Fire Axe and 2 more".to_owned())]);
        assert_eq!(groups, [1, 0, 0, 0]);
        // The groups stay as they are, whatever is nearer.
        let (ones, _) = found("axe");
        assert_eq!(
            ones.iter().map(|o| o.0).collect::<Vec<_>>(),
            [0x1111, 0x3333]
        );
        assert_eq!(found("no such thing"), (Vec::new(), [0, 0, 0, 0]));
    }

    #[test]
    fn digits_find_a_picture_by_its_number() {
        for typed in ["0x0600111", "600111", "0x111"] {
            let (ones, _) = found(typed);
            let ids: Vec<u32> = ones.iter().map(|o| o.0).collect();
            assert_eq!(ids, [0x1111, 0x1114], "{typed}");
        }
        assert_eq!(found("0x06002222").0, [(0x2222, "Iron Sword".to_owned())]);
    }
}
