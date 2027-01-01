//! What things look like in the game's own lists: the icons, as the game makes them of the pictures
//! of a month's data files.
//!
//! The files are the month's own, or the nearest until those are here. An icon is made beside the
//! window when it is first looked at; until then there is room for it, and when the month is
//! another the old one is seen until the new one is there. Without files there are none, and a
//! value that names a picture is its number.

mod board;
pub(crate) mod choose;
mod source;

use std::sync::Arc;

use egui::Context;
use lyceum_annals::{State, Val, View};
use lyceum_widgets::Image;

use self::board::Board;
use self::source::{Source, Tile};
use crate::files::{here, with_last, Files, Here};
use crate::job::{Jobs, Slot};
use crate::panel::Now;
use crate::thing::{value, Thing};

/// So many are made at a time: what is put on the graphics card in one frame is never much.
const BATCH: usize = 64;

/// The field a thing's icon is in, and those of what is over it and under it.
pub(crate) const ICON: &str = "did.Icon";
const OVER: &str = "did.IconOverlay";
const UNDER: &str = "did.IconUnderlay";
/// What else says how an icon looks: the tile it is on, and the color of its contour.
const SORT: &str = "int.ItemType";
const EFFECTS: &str = "int.UiEffects";
/// How a spell is called among all the things of a world, before its number.
const SPELL: &str = "spell ";

/// What a thing's icon is made of, as the world says it: 0 for what it doesn't.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Parts {
    /// The type of the item, which has a tile of its own.
    pub sort: u32,
    pub effects: u32,
    pub icon: u32,
    pub over: u32,
    pub under: u32,
}

/// An icon, by what it is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Looks {
    /// A thing's, as one sees it in a pack.
    Thing(Parts),
    /// A spell's, as in a spellbook.
    Spell(u32),
    /// One picture of the files alone; a large one made small.
    Picture(u32),
}

/// Whether the field `field` is for the number of a picture that is seen by itself: an icon and what
/// is over and under it, a face's parts.
pub(crate) fn is_picture(field: &str) -> bool {
    let of = field.strip_prefix("did.");
    of.is_some_and(|f| f.starts_with("Icon") || f.ends_with("Texture"))
}

/// Whether it is for an icon, or for what is over or under one.
fn is_icon(field: &str) -> bool {
    field.starts_with(ICON)
}

fn whole(v: Option<Val<'_>>) -> u32 {
    v.and_then(Val::int)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0)
}

impl Parts {
    /// Those of what stands as `state`.
    fn of(view: &View<'_>, state: &State) -> Self {
        let of = |name| whole(value(view, state, name));
        Self {
            sort: of(SORT),
            effects: of(EFFECTS),
            icon: of(ICON),
            over: of(OVER),
            under: of(UNDER),
        }
    }
}

impl Looks {
    /// The icon of `thing`, if it is of a kind that has any.
    pub fn of(now: &Now<'_>, thing: &Thing) -> Option<Self> {
        if let Some(id) = thing.own.strip_prefix(SPELL) {
            return id.parse().ok().map(Self::Spell);
        }
        let parts = Parts::of(&now.view(), &thing.state);
        (parts.icon != 0).then_some(Self::Thing(parts))
    }

    /// What the number `v` in the field `field` of a thing looks like. An icon is on the tile of
    /// `sort`, the type of the thing's item.
    pub fn of_value(field: &str, v: Option<Val<'_>>, sort: Option<Val<'_>>) -> Option<Self> {
        let id = Some(whole(v)).filter(|id| *id != 0 && is_picture(field))?;
        Some(match field {
            ICON => Self::Thing(Parts {
                sort: whole(sort),
                icon: id,
                ..Parts::default()
            }),
            _ => Self::Picture(id),
        })
    }

    /// The same for a field of `thing`.
    pub fn of_field(now: &Now<'_>, thing: &Thing, field: &str) -> Option<Self> {
        let view = now.view();
        let of = |f: &str| value(&view, &thing.state, f);
        Self::of_value(field, of(field), of(SORT))
    }
}

/// Whether things of `kind` have icons.
pub(crate) fn have_icons(now: &Now<'_>, kind: u8) -> bool {
    let schema = now.schema();
    let item = &schema.kinds[usize::from(kind)].item;
    item.starts_with(SPELL) || schema.can_have(kind, ICON)
}

/// Some icons to be made of the files that are shown, by the number of the asking.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    n: u64,
    of: u32,
    keys: Vec<Looks>,
}

/// The icons of the window. Nobody reads any until one is looked at.
#[derive(Default)]
pub(crate) struct Icons {
    looked: bool,
    /// The month whose files were asked for.
    works: Option<usize>,
    /// The files for a month with what the world has of its own, and the ones that are shown, by
    /// their number.
    given: Slot<(Here, u64), Option<Arc<Source>>>,
    source: Option<Arc<Source>>,
    of: u32,
    board: Board,
    /// The frame that is laid out, and what it wants that isn't there.
    frame: u64,
    wanted: Vec<Looks>,
    /// What is on its way.
    asked: Option<Asked>,
    n: u64,
    made: Slot<Asked, Vec<(Looks, Option<Tile>)>>,
}

impl std::fmt::Debug for Icons {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Icons")
            .field("looked", &self.looked)
            .field("works", &self.works)
            .field("source", &self.source)
            .field("asked", &self.asked)
            .finish_non_exhaustive()
    }
}

impl Icons {
    /// A frame begins in the month at `at`: what was made since the last is taken in.
    pub fn begin(&mut self, ctx: &Context, jobs: &Jobs, files: &Files, at: usize) {
        self.frame += 1;
        self.follow(jobs, files, at);
        self.take_in(ctx, jobs);
    }

    /// The frame is laid out: what was looked at and isn't there is made.
    pub fn end(&mut self, jobs: &Jobs, files: &Files, at: usize) {
        if self.given.get().is_none() {
            self.follow(jobs, files, at);
        }
        let mut keys = std::mem::take(&mut self.wanted);
        keys.truncate(BATCH);
        let same = |a: &Asked| a.of == self.of && a.keys == keys;
        if keys.is_empty() || self.asked.as_ref().is_some_and(same) {
            return;
        }
        self.n += 1;
        let (n, of) = (self.n, self.of);
        self.asked = Some(Asked { n, of, keys });
        self.ask(jobs);
    }

    /// Whether something that was looked at isn't there yet, or is of other files than there are.
    pub fn is_busy(&self, files: &Files) -> bool {
        let behind = files.there().zip(self.works).is_none_or(|(months, at)| {
            let key = (here(&months, at), files.laid());
            !self.given.has(&key) && !self.given.is_broken(&key)
        });
        self.asked.is_some() || (self.looked && behind)
    }

    /// The graphics device is another, and has none of them.
    pub fn renew(&mut self) {
        self.board = Board::default();
    }

    /// Goes to the files of the month that is worked in: its own, which are made when they can be,
    /// and the nearest until then.
    fn follow(&mut self, jobs: &Jobs, files: &Files, at: usize) {
        let Some(months) = files.there().filter(|_| self.looked) else {
            return;
        };
        if self.works.replace(at) != Some(at) {
            months.want(&with_last(at));
        }
        let key = (here(&months, at), files.laid());
        let was = self.source.clone();
        let new = self.given.want(jobs, &key, move || {
            let (month, _) = months.nearest(at).ok()?;
            let same = was.filter(|w: &Arc<Source>| w.is_like(&month));
            Some(same.unwrap_or_else(|| Arc::new(Source::new(month))))
        });
        if !new {
            return;
        }
        let new = self.given.get().cloned().flatten();
        let same = match (&self.source, &new) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            (self.source, self.of) = (new, self.of + 1);
        }
    }

    fn ask(&mut self, jobs: &Jobs) -> bool {
        let (Some(asked), Some(source)) = (&self.asked, &self.source) else {
            self.asked = None;
            return false;
        };
        let (keys, source) = (asked.keys.clone(), Arc::clone(source));
        let job = move || keys.into_iter().map(|k| (k, source.make(k))).collect();
        self.made.want(jobs, asked, job)
    }

    fn take_in(&mut self, ctx: &Context, jobs: &Jobs) {
        if self.asked.is_none() {
            return;
        }
        if self.ask(jobs) {
            if let (Some(of), Some(made)) = (self.made.key().map(|k| k.of), self.made.get()) {
                for (key, tile) in made {
                    (self.board).put(ctx, *key, tile.as_ref(), of, self.frame);
                }
            }
        }
        if let Some(asked) = self.asked.take_if(|a| self.made.is_broken(a)) {
            for key in asked.keys {
                self.board.put(ctx, key, None, asked.of, self.frame);
            }
        }
        self.asked.take_if(|a| self.made.has(a));
    }

    /// The icon `key`, which is made when it isn't there; `None` when there is none.
    fn image(&mut self, now: &Now<'_>, key: Looks) -> Option<Image> {
        if !now.files.are_given() {
            return None;
        }
        self.looked = true;
        if now.files.months(now).is_none() || self.given.get().is_none() {
            // The files aren't open yet.
            return Some(Image::default());
        }
        let _ = now.files.lay(now);
        self.source.as_ref()?;
        let got = self.board.get(key, self.frame);
        if got.is_none_or(|g| g.of != self.of) && !self.wanted.contains(&key) {
            self.wanted.push(key);
        }
        got.map_or(Some(Image::default()), |g| g.image)
    }

    /// The files the icons are made of.
    fn source(&self) -> Option<Arc<Source>> {
        self.source.clone()
    }
}

impl Now<'_> {
    /// The icon `key`; the default picture while it is made, and nothing when there is none.
    pub(crate) fn icon(&self, key: Looks) -> Option<Image> {
        self.icons.borrow_mut().image(self, key)
    }

    /// Whether there may be any: whether a list has room for them.
    pub(crate) fn has_icons(&self) -> bool {
        let icons = self.icons.borrow();
        self.files.are_given() && icons.given.get().is_none_or(Option::is_some)
    }
}
