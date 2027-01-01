//! One set of data files, as the reading threads share it, and what they find there.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use dereth_assets::{LandblockInfo, Region};
use dereth_primitives::{DataId, Frame};

use crate::block::{self, Rooms, Seeds};
use crate::card::{Ground, Line};
use crate::files::{Changed, Files};
use crate::kept::Shape;
use crate::land::{region, Land, REGION};
use crate::mesh::{Mesh, Models};
use crate::thing::{own, What};

/// What of a landblock is read, and let go, together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Layer {
    /// Its objects and buildings outdoors.
    Standing,
    /// The rooms of its buildings and what is fixed in them.
    Housed,
    /// Its other rooms: a dungeon.
    Dungeon,
    /// What grows from its ground.
    Growth,
}

/// Something of the data files, where they stand it.
#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub what: What,
    pub kind: u32,
    pub cell: u32,
    pub frame: Frame,
    pub size: f32,
    pub shape: Shape,
}

impl Found {
    pub const fn is_room(&self) -> bool {
        matches!(self.what, What::Room { .. })
    }
}

/// What a reading job brings back.
pub(crate) enum Read {
    /// The land, in memory and on the card; nothing when it is what it was.
    Land(Option<(Arc<Land>, Ground)>),
    /// What stands outdoors on every landblock that has anything.
    Standing(Vec<(u16, Vec<Found>)>),
    /// A layer of a landblock. With its rooms comes which of them are its houses'.
    Layer(u16, Layer, Vec<Found>, BTreeSet<u16>),
    /// Models by their places, and the portal records each was read from; no mesh for one the
    /// files don't have.
    Models(Vec<(u32, Option<Mesh>, Box<[DataId]>)>),
}

/// A set of data files being read.
pub(crate) struct Source {
    models: Models,
    region: OnceLock<Option<Region>>,
    seeds: Seeds,
}

impl Source {
    pub fn new(files: Arc<dyn Files>) -> Self {
        Self {
            models: Models::new(files),
            region: OnceLock::new(),
            seeds: Seeds::default(),
        }
    }

    /// `files`, which have nothing but `changed` otherwise than these, with all that was read of
    /// these and is the same; and whether that is all that plants are made from. Nothing when
    /// what changed is part of everything: the region, or a color that something is drawn in.
    pub fn after(&self, files: Arc<dyn Files>, changed: &Changed) -> Option<(Self, bool)> {
        if changed.portal(REGION) {
            return None;
        }
        let seeds = self.seeds.after(changed);
        let same = seeds.is_some();
        let new = Self {
            models: self.models.after(files, changed)?,
            region: self.region.clone(),
            seeds: seeds.unwrap_or_default(),
        };
        Some((new, same))
    }

    fn files(&self) -> &dyn Files {
        self.models.files()
    }

    fn region(&self) -> Option<&Region> {
        self.region.get_or_init(|| region(self.files())).as_ref()
    }

    /// The whole land, where it was `was`; none at all when the files describe no region.
    pub fn land(&self, was: &Land, line: &Line) -> Read {
        let land = self.region().map_or_else(Land::default, |r| {
            Land::read(self.files(), r, self.models.colors())
        });
        read_land(land, was, line)
    }

    /// The land where it was `was` and only `blocks` may be otherwise.
    pub fn land_of(&self, was: &Land, blocks: &[u16], line: &Line) -> Read {
        let mut land = was.clone();
        if self.region().is_some() {
            land.read_again(self.files(), blocks);
        }
        read_land(land, was, line)
    }

    /// Everything that stands outdoors in the world.
    pub fn standing(&self) -> Read {
        use rayon::prelude::*;
        Read::Standing(
            (0..=u16::MAX)
                .into_par_iter()
                .filter_map(|b| Some((b, standing(b, &block::info(self.files(), b)?))))
                .collect(),
        )
    }

    /// What stands outdoors on `block`.
    pub fn standing_on(&self, block: u16) -> Read {
        let info = block::info(self.files(), block);
        let found = info.map_or_else(Vec::new, |i| standing(block, &i));
        Read::Layer(block, Layer::Standing, found, BTreeSet::new())
    }

    /// The rooms of the buildings of `block`, or with `Layer::Dungeon` its others.
    pub fn rooms(&self, block: u16, layer: Layer) -> Read {
        let info = block::info(self.files(), block);
        let rooms = info.map_or_else(Rooms::default, |i| block::rooms(self.files(), block, &i));
        let wanted = |number: &u16| rooms.housed.contains(number) == (layer == Layer::Housed);
        let mut found = Vec::new();
        for room in rooms.rooms.into_iter().filter(|r| wanted(&r.number)) {
            let cell = u32::from(block) << 16 | u32::from(room.number);
            found.push(Found {
                what: What::Room { cell },
                kind: own::ROOM,
                cell,
                frame: room.frame,
                size: 1.0,
                shape: Shape::Room(room.shape),
            });
            found.extend((0..).zip(&room.objects).map(|(index, o)| Found {
                what: What::Fixture { cell, index },
                kind: own::FIXTURE,
                cell,
                frame: o.frame,
                size: 1.0,
                shape: Shape::Model(o.id),
            }));
        }
        Read::Layer(block, layer, found, rooms.housed)
    }

    /// What grows on `block`.
    pub fn growth(&self, block: u16) -> Read {
        let grown = self
            .region()
            .map(|r| self.seeds.grow(self.files(), r, block))
            .unwrap_or_default();
        let found = (0..).zip(grown).map(|(index, g)| Found {
            what: What::Growth { block, index },
            kind: own::GROWTH,
            cell: g.cell.0,
            frame: g.frame,
            size: g.scale,
            shape: Shape::Model(g.gfxobj),
        });
        Read::Layer(block, Layer::Growth, found.collect(), BTreeSet::new())
    }

    /// The models `asked`.
    pub fn models(&self, asked: Vec<(u32, Shape)>) -> Read {
        let read = |(at, shape): (u32, Shape)| {
            let mut from = Vec::new();
            let mesh = match shape {
                Shape::Model(id) => self.models.model(id, &mut from),
                Shape::Room(room) => self.models.room(&room, &mut from),
            };
            from.sort_unstable();
            from.dedup();
            (at, mesh, from.into())
        };
        Read::Models(asked.into_iter().map(read).collect())
    }
}

/// `land` for the view and for the card; nothing when it is `was`.
fn read_land(land: Land, was: &Land, line: &Line) -> Read {
    Read::Land((land != *was).then(|| {
        let ground = Ground::new(line, &land, &land.pictures(), was.form);
        (Arc::new(land), ground)
    }))
}

/// The objects and buildings of `block`, whose record is `info`.
fn standing(block: u16, info: &LandblockInfo) -> Vec<Found> {
    let found = |what, kind, id: DataId, frame: Frame| Found {
        what,
        kind,
        cell: block::cell_at(block, frame.origin),
        frame,
        size: 1.0,
        shape: Shape::Model(id),
    };
    let objects = (0..).zip(&info.objects);
    let buildings = (0..).zip(&info.buildings);
    objects
        .map(|(index, o)| found(What::Object { block, index }, own::OBJECT, o.id, o.frame))
        .chain(buildings.map(|(index, b)| {
            found(
                What::Building { block, index },
                own::BUILDING,
                b.id,
                b.frame,
            )
        }))
        .collect()
}
