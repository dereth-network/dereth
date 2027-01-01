//! The places a character is put at, as a person calls them.

use glam::DVec3;
use lyceum_annals::stands::{met, Point};
use lyceum_annals::tell::number;
use lyceum_annals::{Atlas, ItemId};
use lyceum_play::Place;

use crate::doer::Picture;
use crate::map::found::SPAWNS;

/// A place to be put at, and what it is called.
#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub place: Place,
    pub name: String,
}

/// So many landblocks of one thing are offered.
const MOST: usize = 400;

/// The place of `point`, for the game.
// LINT-OK: places are floats of this size in the game.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn place(point: Point) -> Place {
    Place {
        cell: point.cell,
        at: point.at.map(|v| v as f32),
    }
}

/// Where `at` is, as the game says it: `29.9N, 27.1E`.
pub(crate) fn coordinates(at: DVec3) -> String {
    let part = |v: f64, plus: char, minus: char| {
        let v = (v / 24.0 - 1019.5) / 10.0;
        format!("{:.1}{}", v.abs(), if v < 0.0 { minus } else { plus })
    };
    format!("{}, {}", part(at.y, 'N', 'S'), part(at.x, 'E', 'W'))
}

/// What a person calls `point`: by the nearest town and where it is itself on the land, or by the
/// dungeon it is in, as `atlas` has them.
pub(crate) fn called(atlas: Option<&Atlas>, point: Point) -> String {
    let block = point.block();
    if point.is_inside() {
        if let Some(site) = atlas.and_then(|a| a.beneath(block)) {
            return site.title();
        }
        // The rooms of a house are where it stands.
        if !atlas.is_some_and(|a| a.is_open(block)) {
            return numbered(atlas, block);
        }
    }
    let [x, y, z] = place(point).at;
    let on = lyceum_stage::world(point.cell, dereth_primitives::Vec3::new(x, y, z));
    match atlas.and_then(|a| a.near(point)) {
        Some(site) => format!("{}, {}", site.name, coordinates(on)),
        None => coordinates(on),
    }
}

/// What a person calls the landblock `block` when nothing says a name of it.
pub(crate) fn numbered(atlas: Option<&Atlas>, block: u16) -> String {
    let sort = match atlas.is_some_and(|a| a.is_dungeon(block)) {
        true => "Dungeon",
        false => "Landblock",
    };
    format!("{sort} {block:04X}")
}

/// Where `item` can be met in the month at `at`, and how often at each.
pub(crate) fn of(picture: &Picture, item: ItemId, at: usize) -> Vec<(Point, usize)> {
    let mut all = met(&picture.view(), picture.refs(), SPAWNS, item, at);
    all.truncate(MOST);
    all
}

/// What is said of one of several places to choose from.
pub(crate) fn offered(atlas: Option<&Atlas>, (point, n): (Point, usize)) -> String {
    let name = called(atlas, point);
    match n {
        1 => name,
        n => format!("{name} · {} placements", number(n)),
    }
}
