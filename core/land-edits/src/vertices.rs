//! The terrain vertices the packs set, over the whole world.

use std::collections::BTreeMap;

use dereth_pack::conflict::{self, Claim, Item, Override, Settled};
use dereth_pack::error::{Error, Loc};
use dereth_primitives::land_grid::LandGrid;

use crate::grid::{vertex_owner, world_grid, GROUND_MAX};
use crate::land::PackEdits;

/// One field a vertex edit sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Height,
    Terrain,
    Scene,
    Road,
}

impl Field {
    /// Every field, in the order of [`Field::TABLE`].
    pub const ALL: [Self; 4] = [Self::Height, Self::Terrain, Self::Scene, Self::Road];

    /// The fields as the shared table writes them: each one's name, and its highest value.
    pub const TABLE: [dereth_landscape::VertexField; 4] = [
        dereth_landscape::VertexField {
            name: "height",
            max: 255,
        },
        dereth_landscape::VertexField {
            name: "terrain",
            max: GROUND_MAX,
        },
        dereth_landscape::VertexField {
            name: "scene",
            max: 31,
        },
        dereth_landscape::VertexField {
            name: "road",
            max: 3,
        },
    ];

    /// The field called `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        dereth_landscape::VertexField::find(&Self::TABLE, name).map(|(i, _)| Self::ALL[i])
    }
}

/// Every vertex edit of every pack, by world vertex and field: the value and the file that set it.
pub type VertexSets = BTreeMap<(u32, u32, Field), (u16, Loc)>;

/// Every vertex edit of every pack over the whole world, the source of each field that stands,
/// and what was settled: conflicts and overrides one per run of vertices, by field and sources.
/// A file may set a field again; its later edit stands.
#[must_use]
pub fn gather_vertices(
    packs: &[PackEdits<'_>],
    overrides: &[Override],
    grid: &LandGrid,
) -> (VertexSets, Settled) {
    #[allow(clippy::cast_possible_truncation)] // 8 to 32 squares a block side
    let squares = grid.squares_per_side() as u32;
    let mut claims: BTreeMap<(u32, u32, Field), Vec<(u16, Claim)>> = BTreeMap::new();
    for p in packs {
        for e in p.landblocks {
            let (bx, by) = (u32::from(e.landblock >> 8), u32::from(e.landblock & 0xFF));
            for v in &e.vertices {
                let fields = [
                    (Field::Height, v.item.height.map(u16::from)),
                    (Field::Terrain, v.item.terrain),
                    (Field::Scene, v.item.scene),
                    (Field::Road, v.item.road),
                ];
                for x in v.item.from.0..=v.item.to.0 {
                    for y in v.item.from.1..=v.item.to.1 {
                        let g = (bx * squares + u32::from(x), by * squares + u32::from(y));
                        for (field, value) in fields {
                            let Some(value) = value else { continue };
                            let claim = Claim::new(
                                p.name,
                                &v.at,
                                format!("sets it to {value}"),
                                value.to_string(),
                            );
                            let list = claims.entry((g.0, g.1, field)).or_default();
                            match list.last_mut() {
                                Some(last) if last.1.at.file == v.at.file => *last = (value, claim),
                                _ => list.push((value, claim)),
                            }
                        }
                    }
                }
            }
        }
    }
    let mut sets = VertexSets::new();
    // The vertices of each run, by field, by whether it is a conflict, and by its sources.
    type Runs = BTreeMap<(Field, bool, String), (Vec<(u32, u32)>, Settled)>;
    let mut runs = Runs::new();
    for ((gx, gy, field), list) in claims {
        let (owner, x, y) = vertex_owner(grid, gx, gy);
        let spacing = grid.vertex_spacing();
        let mut item = Item::new(format!("vertex {gx},{gy} {}", field_name(field))).at(
            owner,
            f32::from(x) * spacing,
            f32::from(y) * spacing,
        );
        item.landblocks
            .extend(copies(grid, gx, gy).into_iter().map(|(lb, _, _)| lb));
        let only: Vec<Claim> = list.iter().map(|(_, c)| c.clone()).collect();
        let mut one = Settled::default();
        let w = conflict::settle(overrides, &item, &only, &mut one);
        let (value, claim) = &list[w];
        sets.insert((gx, gy, field), (*value, claim.at.clone()));
        let key = if let Some(c) = one.conflicts.first() {
            (field, true, format!("{:?}", c.claims))
        } else if let Some(o) = one.overridden.first() {
            (field, false, format!("{:?} {:?}", o.winner, o.over))
        } else {
            continue;
        };
        let run = runs.entry(key).or_default();
        run.0.push((gx, gy));
        if run.0.len() == 1 {
            run.1 = one;
        } else {
            for c in &mut run.1.conflicts {
                c.landblocks.extend(&item.landblocks);
            }
            for o in &mut run.1.overridden {
                o.landblocks.extend(&item.landblocks);
            }
        }
    }
    let mut settled = Settled::default();
    for ((field, _, _), (vertices, mut run)) in runs {
        if vertices.len() > 1 {
            let xs = vertices.iter().map(|v| v.0);
            let ys = vertices.iter().map(|v| v.1);
            let what = format!(
                "the {} of {} vertices from {},{} to {},{}",
                field_name(field),
                vertices.len(),
                xs.clone().min().unwrap_or(0),
                ys.clone().min().unwrap_or(0),
                xs.max().unwrap_or(0),
                ys.max().unwrap_or(0),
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

/// A field's name, as an item names it.
#[must_use]
pub const fn field_name(field: Field) -> &'static str {
    Field::TABLE[field as usize].name
}

/// The landblocks holding a copy of world vertex `(gx, gy)` of land grid `grid`, with its place in
/// each: one inside a landblock, two on an edge, four at a corner.
#[must_use]
pub fn copies(grid: &LandGrid, gx: u32, gy: u32) -> Vec<(u16, usize, usize)> {
    world_grid(*grid).copies(gx, gy)
}

/// Refuse a pack's vertex that lies off its landblock on the world's land grid `grid`.
///
/// # Errors
/// The first such vertex, where its file sets it.
pub fn check_vertices(packs: &[PackEdits<'_>], grid: &LandGrid) -> Result<(), Error> {
    let last = grid.squares_per_side();
    for p in packs {
        for e in p.landblocks {
            for v in &e.vertices {
                if usize::from(v.item.to.0.max(v.item.from.0)) > last
                    || usize::from(v.item.to.1.max(v.item.from.1)) > last
                {
                    return Err(Error::source(
                        &v.at,
                        format!("a vertex of this world is [x, y], each 0 to {last}"),
                    ));
                }
            }
        }
    }
    Ok(())
}
