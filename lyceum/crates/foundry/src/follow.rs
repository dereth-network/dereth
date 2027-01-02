//! The pack's outdoor statics and spawns following the ground when a change moves it: each kept
//! as high above the ground as it stood, the ground sampled as the client splits each square into
//! triangles ([`crate::compile::ground`]). A static written to stand on the ground follows of
//! itself when its landblock is compiled again; one written at a height, and every spawn, is moved
//! by how much the ground under it rose or fell. Only what the pack being edited owns moves, and
//! in a world that starts from a month everybody who stands there in it: the base's statics, the
//! server's spawns elsewhere, buildings with the doors and signs at them, and anything in a
//! building's or a dungeon's rooms stay where they are.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use dereth_primitives::Vec3;

use crate::compile::{Field, StaticOrigin};
use crate::edit::{Applied, Op, Session};
use crate::error::Error;
use crate::footprint::Extent;
use crate::mirror::Mirror;
use crate::source::{Height, Place};

/// How far a height may move before it counts as moved, in meters.
const MOVED: f32 = 0.01;

/// How near a building a spawn stays with it: a door, a sign on its wall, in meters.
const AT_BUILDING: f32 = 0.5;

/// One thing that may follow the ground, as it stood before the change.
#[derive(Clone, Debug, PartialEq)]
enum Thing {
    Static {
        landblock: u16,
        index: usize,
        which: StaticOrigin,
        at: Vec3,
    },
    Spawn {
        file: PathBuf,
        guid: String,
        landblock: u16,
        at: Vec3,
        heading: f32,
    },
}

/// A thing and the ground's height under it before the change.
#[derive(Clone, Debug, PartialEq)]
struct Standing {
    thing: Thing,
    ground: f32,
}

impl Thing {
    fn landblock(&self) -> u16 {
        match self {
            Self::Static { landblock, .. } | Self::Spawn { landblock, .. } => *landblock,
        }
    }

    fn at(&self) -> Vec3 {
        match self {
            Self::Static { at, .. } | Self::Spawn { at, .. } => *at,
        }
    }
}

/// The landblocks a change of heights `op` reaches: every landblock each vertex whose height it
/// sets is a vertex of. None for an operation that sets no height.
fn heights_reached(session: &Session, op: &Op) -> BTreeSet<u16> {
    let grid = session.grid();
    let mut out = BTreeSet::new();
    let mut walk = |op: &Op| {
        if let Op::SetVertices(sets) = op {
            for s in sets.iter().filter(|s| s.field == Field::Height) {
                out.extend(
                    crate::compile::copies(&grid, s.gx, s.gy)
                        .into_iter()
                        .map(|(lb, _, _)| lb),
                );
            }
        }
    };
    match op {
        Op::Batch(ops) => ops.iter().for_each(&mut walk),
        other => walk(other),
    }
    out
}

/// The target pack's outdoor statics and spawns on landblocks `lbs`, with the ground under each, and
/// in a world that starts from a month everybody else's spawns too.
fn standing_on(session: &Session, lbs: &BTreeSet<u16>) -> Vec<Standing> {
    let target = session.target();
    let mut out = Vec::new();
    for &lb in lbs {
        let Some(info) = session.statics(lb) else {
            continue;
        };
        for (index, (obj, which)) in info.objects.iter().zip(session.origins(lb)).enumerate() {
            if !matches!(which, StaticOrigin::Pack { pack, .. } if pack == target) {
                continue;
            }
            let at = obj.frame.origin;
            let Some(ground) = session.ground(lb, at.x, at.y) else {
                continue;
            };
            out.push(Standing {
                thing: Thing::Static {
                    landblock: lb,
                    index,
                    which,
                    at,
                },
                ground,
            });
        }
    }
    let months = session.mirror().is_some_and(Mirror::is_begun);
    let spawns = match months {
        true => session.spawns_and(lbs),
        false => session.spawns(),
    };
    for s in spawns {
        let lb = s.landblock();
        let of_it = months || (!s.server && s.pack == target);
        if !of_it || s.cell & 0xFFFF >= 0x0100 || !lbs.contains(&lb) {
            continue;
        }
        let at = s.frame.origin;
        let Some(ground) = session.ground(lb, at.x, at.y) else {
            continue;
        };
        out.push(Standing {
            thing: Thing::Spawn {
                file: s.file.clone(),
                guid: s.guid.clone(),
                landblock: lb,
                at,
                heading: dereth_primitives::frame::get_heading(&s.frame),
            },
            ground,
        });
    }
    out
}

impl Session {
    /// [`Self::apply`] (or [`Self::apply_into_last`], with `into_last`) of a change of the land,
    /// what stands outdoors on the land it moves ([the module](self)) following the ground in the
    /// same step; and how many moved.
    ///
    /// # Errors
    /// As [`Self::apply`]; nothing changes then.
    pub fn apply_following(&mut self, op: &Op, into_last: bool) -> Result<(Applied, usize), Error> {
        self.following(op, |s| {
            if into_last {
                s.apply_into_last(op)
            } else {
                s.apply(op)
            }
        })
    }

    /// `op` made a step by `apply` (an [`Self::apply`] of it, or one with its own label), what
    /// stands outdoors on the land it moves following the ground in the same step; and how many
    /// moved.
    pub(crate) fn following(
        &mut self,
        op: &Op,
        apply: impl FnOnce(&mut Self) -> Result<Applied, Error>,
    ) -> Result<(Applied, usize), Error> {
        let reached = heights_reached(self, op);
        let before = standing_on(self, &reached);
        let mut applied = apply(self)?;
        let mut moved = 0;
        let mut ops = Vec::new();
        let mut buildings: BTreeMap<u16, Vec<Extent>> = BTreeMap::new();
        for s in before {
            let lb = s.thing.landblock();
            let at = s.thing.at();
            let Some(ground) = self.ground(lb, at.x, at.y) else {
                continue;
            };
            let rise = ground - s.ground;
            if rise.abs() < MOVED {
                continue;
            }
            if matches!(s.thing, Thing::Spawn { .. }) {
                let extents = (buildings.entry(lb)).or_insert_with(|| self.building_extents(lb));
                if extents.iter().any(|b| b.reaches(at, AT_BUILDING)) {
                    continue;
                }
            }
            moved += 1;
            let z = at.z + rise;
            match s.thing {
                Thing::Static { index, which, .. } => {
                    // One written to stand on the ground has followed of itself.
                    let now = self
                        .statics(lb)
                        .and_then(|i| i.objects.get(index).map(|o| o.frame.origin.z));
                    if now.is_some_and(|n| (n - z).abs() < MOVED) {
                        continue;
                    }
                    ops.push(Op::MoveStatic {
                        landblock: lb,
                        which,
                        at: Some(Place {
                            x: at.x,
                            y: at.y,
                            z: Height::At(z),
                        }),
                        rotation: None,
                    });
                }
                Thing::Spawn {
                    file,
                    guid,
                    heading,
                    ..
                } => ops.push(Op::MoveSpawn {
                    file,
                    guid,
                    origin: Vec3::new(at.x, at.y, z),
                    heading,
                }),
            }
        }
        if !ops.is_empty() {
            let more = self.apply_into_last(&Op::Batch(ops))?;
            applied.touched.add(more.touched);
        }
        Ok((applied, moved))
    }
}
