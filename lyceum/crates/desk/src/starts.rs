//! Where the characters of a month start: at the world's own places, when its rules say so and it
//! has any, and else at those that the client's files offer who makes a character.

use std::collections::BTreeMap;

use dereth_assets::tables::world_start_area;
use dereth_primitives::asset::ContainerEra;
use glam::DVec3;
use lyceum_annals::{laws, Atlas};
use lyceum_dats::{Months, Whose};
use lyceum_stage::world;

use crate::doer::Picture;
use crate::files::{here, Here};
use crate::job::Slot;
use crate::panel::Now;

/// The rule that says which places they are, and what it is for the world's own.
pub(crate) const RULE: &str = "start";
const OWN: &str = "world";

/// Where the characters of a month start.
#[derive(Debug, PartialEq)]
pub(crate) struct Starts {
    pub areas: Vec<Area>,
    pub by: By,
}

/// A place that a character starts at, with the spots of it one of which is taken.
#[derive(Debug, PartialEq)]
pub(crate) struct Area {
    pub name: String,
    pub spots: Vec<Spot>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub cell: u32,
    /// Where in the world it is.
    pub at: DVec3,
}

impl Spot {
    // LINT-OK: a cell's landblock is its high half.
    #[allow(clippy::cast_possible_truncation)]
    pub const fn block(&self) -> u16 {
        (self.cell >> 16) as u16
    }

    /// Whether it is in a room, not on the land.
    pub const fn is_inside(&self) -> bool {
        self.cell & 0xFFFF >= 0x100
    }
}

/// Who says where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum By {
    /// The world, by points of its own.
    World,
    /// The client's files, and whose they are.
    Files(Whose),
}

impl Starts {
    /// Those of the month at `at`; nothing when only files could say, and none can be read.
    fn of(picture: &Picture, months: Option<&Months>, at: usize) -> Option<Self> {
        let view = picture.view();
        let rule = laws::called(&view, RULE).at(at).value;
        let own = rule.and_then(|v| v.str()) == Some(OWN);
        let areas = if own {
            points(&Atlas::of(&view, at, &BTreeMap::new()))
        } else {
            Vec::new()
        };
        if !areas.is_empty() {
            let by = By::World;
            return Some(Self { areas, by });
        }
        let (month, whose) = months?.nearest(at).ok()?;
        let areas = month.starts()?.into_iter().map(|a| Area {
            name: a.name,
            spots: a
                .locations
                .iter()
                .map(|l| Spot {
                    cell: l.cell.raw(),
                    at: world(l.cell.raw(), l.frame.origin),
                })
                .collect(),
        });
        Some(Self {
            areas: areas.filter(|a| !a.spots.is_empty()).collect(),
            by: By::Files(whose),
        })
    }

    /// The landblocks they are in.
    pub fn land(&self) -> Vec<u16> {
        let spots = self.areas.iter().flat_map(|a| &a.spots);
        spots.map(Spot::block).collect()
    }

    /// Who says where they are, as a person reads it.
    pub fn says(&self, now: &Now<'_>) -> String {
        let whose = match self.by {
            By::World => return "Locations come from the world's points of interest.".to_owned(),
            By::Files(_) if now.world.annals.own_land => {
                "Locations come from the world's own land".to_owned()
            }
            By::Files(Whose::Own) => "Locations come from the client's DAT files".to_owned(),
            By::Files(Whose::Month(at)) => {
                format!("Locations come from {}'s DAT files", now.month(at))
            }
            By::Files(Whose::Pair(ContainerEra::Classic)) => {
                "Locations come from the last DAT files before Throne of Destiny".to_owned()
            }
            By::Files(Whose::Pair(ContainerEra::Modern)) => {
                "Locations come from the final DAT files".to_owned()
            }
        };
        format!("{whose} and can't be changed here.")
    }

    /// What the first `most` of the places are called, and how many more there are.
    pub fn names(&self, most: usize) -> String {
        let names: Vec<&str> = self.areas.iter().map(|a| a.name.as_str()).collect();
        let more = names.len().saturating_sub(most);
        let said = names[..names.len() - more].join(", ");
        match more {
            0 => said,
            n => format!("{said} and {n} more"),
        }
    }
}

/// The world's own places among those that have a name, each with all of its spots.
fn points(atlas: &Atlas) -> Vec<Area> {
    let mut out: Vec<Area> = Vec::new();
    for site in atlas.sites().iter().filter(|s| !s.shared) {
        let Some(name) = world_start_area(&site.name) else {
            continue;
        };
        let at = world(site.cell, dereth_primitives::Vec3::ZERO) + DVec3::from_array(site.at);
        let spot = Spot {
            cell: site.cell,
            at,
        };
        match out.iter_mut().find(|a| a.name.eq_ignore_ascii_case(name)) {
            Some(area) => area.spots.push(spot),
            None => out.push(Area {
                name: name.to_owned(),
                spots: vec![spot],
            }),
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Which places were looked up: those of a picture, in a month, by the files that were here.
type Key = (u64, usize, Option<Here>);

/// The places of the month that is worked in, looked up when they are asked for.
#[derive(Debug, Default)]
pub(crate) struct Held(Slot<Key, Option<Starts>>);

impl Held {
    /// Those of the month: nothing until they were looked up, and nothing in it where nobody at
    /// hand can say.
    pub fn get(&mut self, now: &Now<'_>) -> Option<Option<&Starts>> {
        let months = now.files.months(now);
        if months.is_none() && now.files.are_given() {
            return None;
        }
        let at = now.at;
        let key = (
            now.picture.revision,
            at,
            months.as_ref().map(|m| here(m, at)),
        );
        let picture = std::sync::Arc::clone(now.picture);
        (self.0).want(now.jobs, &key, move || {
            Starts::of(&picture, months.as_deref(), at)
        });
        // Those of before the last change will do until it is taken in.
        let there = self.0.key().is_some_and(|k| k.1 == at);
        self.0.get().filter(|_| there).map(Option::as_ref)
    }
}
