//! The points of a world's scenery layer the packs paint.

use std::collections::{BTreeMap, BTreeSet};

use dereth_pack::conflict::{self, Claim, Item, Override, Settled};
use dereth_pack::error::{Error, Loc};
use dereth_pack::Dialect;
use dereth_primitives::land_grid::LandGrid;

use crate::land::{Below, Land, PackEdits, Part, Staged};
use crate::rows::NO_KIND;

/// Every scenery point every pack sets, by tile and place in the tile: the kind that stands
/// (`None` for none), and where it was set.
pub type PointSets = BTreeMap<(u16, u16, u8, u8), (Option<String>, Loc)>;

/// Where a scenery point (counted from the layer's origin) stands: its landblock and its
/// landblock meters ([`point_place`]).
pub type PointPlace<'a> = &'a dyn Fn((u32, u32)) -> (u16, f32, f32);

/// The world's scenery layer, read from its head record under the packs: `None` for a world
/// without one.
pub fn scenery_head(below: &dyn Below) -> Option<dereth_scenery::layer::Head> {
    let (bytes, _) = below.portal(dereth_scenery::layer::HEAD)?;
    dereth_scenery::layer::Head::decode(&bytes).ok()
}

/// Where scenery point `(i, j)` of tile `(tx, ty)` of the layer `head` stands: its landblock of
/// land grid `grid`, and its landblock meters.
#[must_use]
pub fn point_place(
    grid: &LandGrid,
    head: &dereth_scenery::layer::Head,
    point: (u32, u32),
) -> (u16, f32, f32) {
    #[allow(clippy::cast_precision_loss)] // lattice points, a few hundred thousand at most
    let (x, y) = (
        head.origin[0] + point.0 as f32 * head.spacing,
        head.origin[1] + point.1 as f32 * head.spacing,
    );
    #[allow(clippy::cast_precision_loss)]
    let block = grid.squares_per_side() as f32 * grid.vertex_spacing();
    let (bx, by) = ((x / block).floor(), (y / block).floor());
    // LINT-OK: a landblock of the world, 0 to 254 a side.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lb = ((bx.clamp(0.0, 254.0) as u16) << 8) | by.clamp(0.0, 254.0) as u16;
    (lb, x - bx * block, y - by * block)
}

/// Every scenery point of every pack, the source of each that stands, and what was settled:
/// conflicts and overrides one per run of points, by tile and sources. A file may set a point
/// again; its later row stands. `place` says where a point of the world's layer stands, when the
/// world has one.
#[must_use]
pub fn gather_points(
    packs: &[PackEdits<'_>],
    overrides: &[Override],
    place: Option<PointPlace<'_>>,
    squares: u32,
) -> (PointSets, Settled) {
    type Claims = BTreeMap<(u16, u16, u8, u8), Vec<(Option<String>, Claim)>>;
    let mut claims = Claims::new();
    for p in packs {
        for e in p.scenery {
            let (tx, ty) = e.tile;
            for pt in &e.points {
                let kind = pt.item.kind.clone();
                let said = kind.as_deref().unwrap_or(NO_KIND);
                for i in pt.item.from.0..=pt.item.to.0 {
                    for j in pt.item.from.1..=pt.item.to.1 {
                        let claim = Claim::new(p.name, &pt.at, format!("grows {said}"), said);
                        let list = claims.entry((tx, ty, i, j)).or_default();
                        match list.last_mut() {
                            Some(last) if last.1.at.file == pt.at.file => {
                                *last = (kind.clone(), claim);
                            }
                            _ => list.push((kind.clone(), claim)),
                        }
                    }
                }
            }
        }
    }
    let mut sets = PointSets::new();
    // The points of each run, by tile, by whether it is a conflict, and by its sources.
    type Runs = BTreeMap<((u16, u16), bool, String), (Vec<(u8, u8)>, Settled)>;
    let mut runs = Runs::new();
    for ((tx, ty, i, j), list) in claims {
        let mut item = Item::new(format!("scenery point {i},{j} of tile {tx:03X}{ty:03X}"));
        if let Some(place) = place {
            let point = (
                u32::from(tx) * squares + u32::from(i),
                u32::from(ty) * squares + u32::from(j),
            );
            let (lb, x, y) = place(point);
            item = item.at(lb, x, y);
        }
        let only: Vec<Claim> = list.iter().map(|(_, c)| c.clone()).collect();
        let mut one = Settled::default();
        let w = conflict::settle(overrides, &item, &only, &mut one);
        let (kind, claim) = &list[w];
        sets.insert((tx, ty, i, j), (kind.clone(), claim.at.clone()));
        let key = if let Some(c) = one.conflicts.first() {
            ((tx, ty), true, format!("{:?}", c.claims))
        } else if let Some(o) = one.overridden.first() {
            ((tx, ty), false, format!("{:?} {:?}", o.winner, o.over))
        } else {
            continue;
        };
        let run = runs.entry(key).or_default();
        run.0.push((i, j));
        if run.0.len() == 1 {
            run.1 = one;
        }
    }
    let mut settled = Settled::default();
    for (((tx, ty), _, _), (points, mut run)) in runs {
        if points.len() > 1 {
            let is = points.iter().map(|p| p.0);
            let js = points.iter().map(|p| p.1);
            let what = format!(
                "the scenery of {} points of tile {tx:03X}{ty:03X} from {},{} to {},{}",
                points.len(),
                is.clone().min().unwrap_or(0),
                js.clone().min().unwrap_or(0),
                is.max().unwrap_or(0),
                js.max().unwrap_or(0),
            );
            for c in &mut run.conflicts {
                what.clone_into(&mut c.what);
            }
            for o in &mut run.overridden {
                what.clone_into(&mut o.what);
            }
        }
        settled.extend(run);
    }
    (sets, settled)
}

/// The points of the world's scenery layer the packs set, as [`gather_points`] gathers them over
/// the layer `below` has: its conflicts placed where they stand on land grid `grid`.
#[must_use]
pub fn gather_world_points(
    packs: &[PackEdits<'_>],
    below: &dyn Below,
    overrides: &[Override],
    grid: LandGrid,
) -> (PointSets, Settled) {
    let head = scenery_head(below);
    let place = head
        .as_ref()
        .map(|h| move |p: (u32, u32)| point_place(&grid, h, p));
    let squares = head.as_ref().map_or(1, |h| h.squares);
    gather_points(
        packs,
        overrides,
        place
            .as_ref()
            .map(|f| f as &dyn Fn((u32, u32)) -> (u16, f32, f32)),
        squares,
    )
}

/// The summary line of scenery tile `(tx, ty)`, painted.
#[must_use]
pub fn scenery_said(tile: (u16, u16)) -> String {
    format!("scenery {:03X}{:03X}: kinds painted", tile.0, tile.1)
}

/// The tiles of the world's scenery layer the packs paint (of the tiles in `only`, or every one),
/// each its record under the packs (or none, a tile of no kinds and no water) with their points
/// set.
pub fn edit_scenery<D: Dialect>(
    packs: &[PackEdits<'_>],
    below: &dyn Below,
    c: &mut Land<D>,
    only: Option<&BTreeSet<(u16, u16)>>,
) -> Result<(), Error> {
    let (points, settled) = gather_world_points(packs, below, &c.overrides, c.grid);
    c.settled.insert(Part::Scenery, settled);
    let Some(((_, _, _, _), (_, first))) = points.iter().next() else {
        return Ok(());
    };
    let Some(head) = scenery_head(below) else {
        return Err(Error::source(
            first,
            "the world has no scenery layer for its scenery rows to paint",
        ));
    };
    let n = head.squares;
    let kinds: std::collections::HashMap<&str, u8> = head
        .kinds
        .iter()
        .enumerate()
        .filter_map(|(i, (name, _))| Some((name.as_str(), u8::try_from(i + 1).ok()?)))
        .collect();
    let mut tiles: BTreeMap<(u16, u16), (dereth_scenery::Tile, u16)> = BTreeMap::new();
    for ((tx, ty, i, j), (kind, at)) in &points {
        let tile = (*tx, *ty);
        if only.is_some_and(|o| !o.contains(&tile)) {
            continue;
        }
        if u32::from(*i) >= n || u32::from(*j) >= n {
            return Err(Error::source(
                at,
                format!(
                    "a scenery point is 0 to {} in a tile of {n} squares a side",
                    n - 1
                ),
            ));
        }
        let k = match kind {
            None => 0,
            Some(name) => *kinds.get(name.as_str()).ok_or_else(|| {
                Error::source(
                    at,
                    format!("the world's scenery layer has no kind named \"{name}\""),
                )
            })?,
        };
        let (t, _) = match tiles.entry(tile) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let id = dereth_scenery::layer::tile_record(u32::from(tile.0), u32::from(tile.1))
                    .unwrap_or(0);
                let held = below.portal(id);
                let t = match &held {
                    Some((bytes, _)) => dereth_scenery::Tile::decode(bytes, n).map_err(|e| {
                        Error::Dat(format!("scenery tile {:03X}{:03X}: {e}", tile.0, tile.1))
                    })?,
                    None => dereth_scenery::Tile {
                        water: None,
                        kinds: vec![0; usize::try_from(n * n).unwrap_or(0)],
                    },
                };
                e.insert((t, held.map_or(1, |(_, v)| v)))
            }
        };
        t.kinds[usize::from(*i) * n as usize + usize::from(*j)] = k;
    }
    for (tile, (t, version)) in tiles {
        let id =
            dereth_scenery::layer::tile_record(u32::from(tile.0), u32::from(tile.1)).unwrap_or(0);
        c.summary.push(scenery_said(tile));
        c.portal.insert(
            id,
            Staged {
                bytes: t.encode().into(),
                version,
            },
        );
    }
    c.summary.sort();
    Ok(())
}
