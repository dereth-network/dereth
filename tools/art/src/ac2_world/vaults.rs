//! AC2's dungeons as AC1's: every AC2 block's cells that no building takes as its rooms, written
//! as AC1 cells under an AC1 block ([`every`]). Each AC2 cell mesh is an AC1 environment of one
//! cell shape, as AC2's rooms in buildings are ([`rooms`]); each cell keeps its place and its links
//! to its neighbors, and its list of the cells it sees is made by sight
//! ([`rooms::lists_by_sight`]).
//!
//! **Where:** a dungeon the list names (`--vaults LIST`) goes where it says (Arwic's vault under
//! its entrance); every other goes under a free AC1 block, one holding no cells and lying wholly
//! beyond AC2's landmass, under the sea as AC1 keeps its own dungeons off the map. Its AC2 block's
//! corner stands [`CORNER`] meters in from the AC1 block's, so its 160 m lie inside the 192, at
//! AC2's heights lowered as the land's are. Whether a portal leads into it is the world's to say.
//!
//! The objects AC2 places in a cell stand in it as AC1 statics ([`statics::CellObjects`]): its
//! props, and the whole of some dungeons, whose cells' meshes hold nothing but their doorways.
//!
//! AC2 lights its dungeons with point lights it lists for the block, baked into its meshes' vertices;
//! AC1 lights a cell from the light-bearing statics in it and near it. Each of AC2's point lights
//! becomes a static in the cell AC2 names, a setup of no parts with one light of AC2's color and
//! reach.
//!
//! The list: a dungeon a line, `AC2BLOCK AC1BLOCK X Y Z` (`00DE 6E8F 69.8 243.9 -11.7`): the AC2
//! block's corner stands at `X Y Z` in the AC1 block; `#` starts a comment.

use std::collections::BTreeMap;

use auberean_world::inside::{Light, LightKind};

use crate::ac2_look::source::Ac2;
use auberean_world::records::WorldRecords;
use dereth_assets::world::{CellPortal, ObjectEntry};
use dereth_assets::EnvCell;
use dereth_primitives::frame::V3;
use dereth_primitives::{DataId, Frame, Quat, Vec3};

use crate::ac2_world::art::{Ids, Pictures, Records};
use crate::ac2_world::rooms;
use crate::ac2_world::statics;

/// An AC2 dungeon block and where its cells go.
#[derive(Clone, Debug, PartialEq)]
pub struct Vault {
    pub ac2: (i32, i32),
    pub block: (usize, usize),
    pub at: Vec3,
}

/// The list's dungeons.
///
/// # Errors
/// A line that does not read.
pub fn parse_list(text: &str) -> Result<Vec<Vault>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        let bad = || format!("vaults line {}: `{line}`", n + 1);
        if f.len() != 5 {
            return Err(bad());
        }
        let hex = |s: &str| u16::from_str_radix(s, 16).map_err(|_| bad());
        let num = |s: &str| s.parse::<f32>().map_err(|_| bad());
        let (a, b) = (hex(f[0])?, hex(f[1])?);
        out.push(Vault {
            ac2: (i32::from(a >> 8), i32::from(a & 0xFF)),
            block: (usize::from(b >> 8), usize::from(b & 0xFF)),
            at: Vec3::new(num(f[2])?, num(f[3])?, num(f[4])?),
        });
    }
    Ok(out)
}

/// How far in from a free AC1 block's corner an AC2 dungeon block's corner stands, meters.
pub const CORNER: f32 = 16.0;

/// How many cells AC2 block `ac2`'s cell count names that its file doesn't hold.
#[must_use]
pub fn missing(wr: &WorldRecords, ac2: (i32, i32)) -> usize {
    wr.landblock_info(ac2.0, ac2.1)
        .map_or(0, |info| info.cell_count as usize - lows(wr, ac2).len())
}

/// The AC2 cells of AC2 block `ac2` the world holds, by number.
#[must_use]
pub fn lows(wr: &WorldRecords, ac2: (i32, i32)) -> Vec<u16> {
    let Some(info) = wr.landblock_info(ac2.0, ac2.1) else {
        return Vec::new();
    };
    (0..info.cell_count)
        .filter_map(|i| 0x0100u16.checked_add(u16::try_from(i).ok()?))
        .filter(|&low| wr.cell(ac2.0, ac2.1, low).is_some())
        .collect()
}

/// Every AC2 dungeon and where it goes: each AC2 block's cells less those `taken` (a building's
/// rooms), where the list puts it (`listed`) or under the next of the `free` AC1 blocks, its
/// corner [`CORNER`] in and lowered as the land is.
pub fn every(
    wr: &WorldRecords,
    taken: &BTreeMap<(i32, i32), std::collections::BTreeSet<u16>>,
    listed: &[Vault],
    free: &mut dyn Iterator<Item = (usize, usize)>,
) -> Result<Vec<(Vault, Vec<u16>)>, String> {
    let blocks = (0..255i32)
        .flat_map(|x| (0..255i32).map(move |y| (x, y)))
        .map(|b| (b, lows(wr, b)));
    place(blocks, taken, listed, free)
}

/// Where each AC2 block's cells (`blocks`, in order) go as a dungeon: those `taken` left out, a
/// block with none left skipped, one the list names where it says, the rest each under the next of
/// the `free` AC1 blocks.
fn place(
    blocks: impl Iterator<Item = ((i32, i32), Vec<u16>)>,
    taken: &BTreeMap<(i32, i32), std::collections::BTreeSet<u16>>,
    listed: &[Vault],
    free: &mut dyn Iterator<Item = (usize, usize)>,
) -> Result<Vec<(Vault, Vec<u16>)>, String> {
    let mut out = Vec::new();
    for (b, lows) in blocks {
        let cells: Vec<u16> = lows
            .into_iter()
            .filter(|l| !taken.get(&b).is_some_and(|t| t.contains(l)))
            .collect();
        if cells.is_empty() {
            continue;
        }
        let v = match listed.iter().find(|v| v.ac2 == b) {
            Some(v) => v.clone(),
            None => Vault {
                ac2: b,
                block: free
                    .next()
                    .ok_or("no free AC1 block left for AC2's dungeons")?,
                at: Vec3::new(CORNER, CORNER, -crate::ac2_world::table::SEA),
            },
        };
        out.push((v, cells));
    }
    Ok(out)
}

/// The appearances AC2's dungeons dress their kits' pieces in, by appearance key: the basic halls'
/// haunted (also the mine's) and emplite looks, the palace's broken one, the castle's human one,
/// and the stones, ice, volcanic rock, chaos and olthoi hive AC2's caves are drawn in. A cell can
/// name a few more, which draw a piece as its own or dress the outdoor rooms of towns.
pub const DUNGEON_LOOKS: [u32; 15] = [
    0x4100_0008,
    0x4100_0009,
    0x4100_000A,
    0x4100_000B,
    0x4100_000F,
    0x4100_0018,
    0x4100_001F,
    0x4100_0023,
    0x4100_0026,
    0x4100_0029,
    0x4100_002A,
    0x4100_002B,
    0x4100_002C,
    0x4100_002D,
    0x4100_002F,
];

/// AC2's lights as statics, by the AC2 cell they stand in.
pub type Lit = BTreeMap<u16, Vec<ObjectEntry>>;

/// AC2's lights standing in the cells `numbers` holds (AC2's number to the cell's), as statics by
/// the AC2 cell they stand in, each at `place` of its AC2 block point; and how many were placed and
/// left out (directional, or in no cell made).
///
/// # Errors
/// A record that will not encode.
pub fn lights_in(
    wr: &WorldRecords,
    ac2: (i32, i32),
    numbers: &BTreeMap<u16, u16>,
    place: &dyn Fn(Vec3) -> Vec3,
    ids: &mut Ids,
    out: &mut Records,
) -> Result<(Lit, usize, usize), String> {
    let mut lit: BTreeMap<u16, Vec<ObjectEntry>> = BTreeMap::new();
    let mut setups: BTreeMap<(u32, u32, u32), DataId> = BTreeMap::new();
    let (mut lights, mut lights_left) = (0, 0);
    if let Some(li) = wr.light_info(ac2.0, ac2.1) {
        for l in &li.lights {
            let o = Vec3::new(l.origin.x, l.origin.y, l.origin.z);
            let (light, _, _) = Light::of_properties(
                l.cell.0,
                auberean_primitives::Vec3::new(o.x, o.y, o.z),
                &l.properties,
            );
            let low = u16::try_from(l.cell.0 & 0xFFFF).unwrap_or(0);
            if light.kind == LightKind::Directional || !numbers.contains_key(&low) {
                lights_left += 1;
                continue;
            }
            let key = (
                argb(&light),
                light.most_range.max(light.range).to_bits(),
                light.intensity.to_bits(),
            );
            let setup = match setups.get(&key) {
                Some(&s) => s,
                None => {
                    let s = ac2_light_setup(&light, ids, out)?;
                    setups.insert(key, s);
                    s
                }
            };
            lit.entry(low).or_default().push(ObjectEntry {
                id: setup,
                frame: Frame::new(place(o), Quat::IDENTITY),
            });
            lights += 1;
        }
    }
    Ok((lit, lights, lights_left))
}

/// What the dungeons made share: each AC2 cell mesh's environment and each material's surface,
/// made once for all of them (AC2's dungeons are built of the same kits).
#[derive(Default)]
pub struct Shared {
    environments: BTreeMap<u32, Option<rooms::Room>>,
    surfaces: BTreeMap<dereth_ac2_convert::surface::MadeKey, dereth_ac2_convert::surface::Made>,
    /// The looks the dungeons' cells dress their meshes in.
    looks: rooms::Looks,
    /// The objects AC2 places in the dungeons' cells, and how many were placed and left out.
    pub(crate) objects: statics::CellObjects,
}

impl Shared {
    /// Nothing made yet but the objects `objects` has made.
    pub(crate) fn with_objects(objects: statics::CellObjects) -> Self {
        Self {
            objects,
            ..Self::default()
        }
    }

    /// The looks the dungeons' cells dress their meshes in, each made once: by mesh, appearance key
    /// and strength, the surfaces in the mesh's materials' order.
    pub fn looks(&self) -> &rooms::Looks {
        &self.looks
    }

    /// Each AC2 cell mesh made and its environment; a mesh that makes no cell is left out.
    pub fn environments(&self) -> impl Iterator<Item = (u32, &rooms::Room)> {
        self.environments
            .iter()
            .filter_map(|(&m, r)| Some((m, r.as_ref()?)))
    }

    /// Each of `meshes` (a cell mesh and its environment's surfaces in the mesh's own look) in
    /// each of [`DUNGEON_LOOKS`] that changes its materials: the mesh, the appearance key and the
    /// surfaces, in the environment's slots, the clear one last as in its own. A look that changes
    /// none of a mesh's materials gives no line: the mesh is drawn in it with its own surfaces. A
    /// world builder dresses a new room in any of them with no AC2 files.
    ///
    /// # Errors
    /// A picture that will not read.
    pub fn every_look(
        &mut self,
        meshes: &[(u32, Vec<DataId>)],
        wr: &WorldRecords,
        ac2: &Ac2,
        pictures: &mut Pictures,
        ids: &mut Ids,
        out: &mut Records,
    ) -> Result<Vec<(u32, u32, Vec<DataId>)>, String> {
        let mut rows = Vec::new();
        for (mesh, own) in meshes {
            for &key in &DUNGEON_LOOKS {
                let s = rooms::surfaces_in_look(
                    *mesh,
                    key,
                    0.0,
                    own,
                    &mut self.looks,
                    wr,
                    ac2,
                    pictures,
                    ids,
                    out,
                    &mut self.surfaces,
                )?;
                if s != *own {
                    rows.push((*mesh, key, s));
                }
            }
        }
        Ok(rows)
    }

    /// The environments of every cell mesh `dungeons` name that none is made for yet, made at
    /// once: each made in turn but for its cells' trees, the trees built side by side, and each
    /// stored in turn, so they take the ids they would made one by one.
    ///
    /// # Errors
    /// A picture that will not read, or a shape the tree builder can't cut.
    pub fn make_environments(
        &mut self,
        dungeons: &[(Vault, Vec<u16>)],
        wr: &WorldRecords,
        ac2: &Ac2,
        pictures: &mut Pictures,
        ids: &mut Ids,
        out: &mut Records,
    ) -> Result<(), String> {
        let mut meshes: Vec<u32> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (v, lows) in dungeons {
            for &low in lows {
                if let Some(c) = wr.cell(v.ac2.0, v.ac2.1, low) {
                    if !self.environments.contains_key(&c.mesh.0) && seen.insert(c.mesh.0) {
                        meshes.push(c.mesh.0);
                    }
                }
            }
        }
        let mut pending = Vec::with_capacity(meshes.len());
        for &mesh in &meshes {
            pending.push(std::sync::Mutex::new(dereth_ac2_convert::cell::pending(
                wr,
                ac2,
                mesh,
                pictures,
                ids,
                out,
                &mut self.surfaces,
            )?));
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let built: Vec<std::sync::Mutex<Option<Result<dereth_ac2_convert::cell::Built, String>>>> =
            (0..pending.len())
                .map(|_| std::sync::Mutex::new(None))
                .collect();
        let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(slot) = pending.get(k) else { break };
                    if let Some(p) = slot.lock().expect("a pending environment").take() {
                        *built[k].lock().expect("a built environment") = Some(p.build());
                    }
                });
            }
        });
        for (mesh, b) in meshes.into_iter().zip(built) {
            let room = match b.into_inner().expect("a built environment") {
                Some(b) => Some(b?.store(ids, out)),
                None => None,
            };
            self.environments.insert(mesh, room);
        }
        Ok(())
    }
}

/// A dungeon made: its cells, numbered from 0 within it (renumbered when added to the block,
/// [`rooms::add_cells`]), and each AC2 cell's number among them.
pub struct Made {
    pub ac2: (i32, i32),
    pub block: (usize, usize),
    pub at: Vec3,
    pub cells: Vec<EnvCell>,
    pub numbers: BTreeMap<u16, u16>,
    /// AC2's portals that lead nowhere in the block, left closed.
    pub closed: usize,
    /// AC2's lights placed, and those left out (directional, or in no cell made).
    pub lights: usize,
    pub lights_left: usize,
    /// The AC2 cells whose mesh makes no cell, left out.
    pub cells_left: usize,
}

/// A cell flag: static objects follow.
pub(crate) const WITH_STATICS: u32 = 2;
use dereth_ac2_convert::light::{ac2_light_setup, argb};

/// The dungeon `v` names, its cells `lows` (AC2's numbers) made, each with the objects AC2 places
/// in it (its models at most `max_levels` levels of detail) and the lights standing in it.
///
/// # Errors
/// A record that will not encode.
#[allow(clippy::too_many_arguments)]
pub fn make(
    v: &Vault,
    lows: &[u16],
    wr: &WorldRecords,
    ac2: &Ac2,
    pictures: &mut Pictures,
    ids: &mut Ids,
    out: &mut Records,
    shared: &mut Shared,
    max_levels: usize,
) -> Result<Made, String> {
    let Shared {
        environments,
        surfaces: made_statics,
        looks,
        objects,
    } = shared;
    let mut kept = Vec::new();
    for &low in lows {
        let c = wr
            .cell(v.ac2.0, v.ac2.1, low)
            .ok_or("a cell went missing")?;
        if let std::collections::btree_map::Entry::Vacant(slot) = environments.entry(c.mesh.0) {
            slot.insert(rooms::environment(
                wr,
                ac2,
                c.mesh.0,
                pictures,
                ids,
                out,
                made_statics,
            )?);
        }
        if environments[&c.mesh.0].is_some() {
            kept.push(low);
        }
    }
    let numbers: BTreeMap<u16, u16> = kept
        .iter()
        .enumerate()
        .map(|(k, &low)| (low, u16::try_from(k).unwrap_or(u16::MAX)))
        .collect();
    // AC2's lights, by the cell they stand in.
    let (mut lit, lights, lights_left) =
        lights_in(wr, v.ac2, &numbers, &|o| v.at.add(o), ids, out)?;
    let mut cells = Vec::with_capacity(kept.len());
    let mut closed = 0;
    for &low in &kept {
        let c = wr
            .cell(v.ac2.0, v.ac2.1, low)
            .ok_or("a cell went missing")?;
        let Some((env, own, portal_polygons, _)) = environments[&c.mesh.0].clone() else {
            continue;
        };
        let surfaces =
            rooms::surfaces_of_cell(&c, &own, looks, wr, ac2, pictures, ids, out, made_statics)?;
        let mut portals = Vec::with_capacity(c.portals.len());
        for p in &c.portals {
            let Some(&polygon_id) = portal_polygons.get(usize::from(p.portal)) else {
                closed += 1;
                continue;
            };
            let Some(&other) = numbers.get(&p.other_cell) else {
                closed += 1;
                continue;
            };
            portals.push(CellPortal {
                flags: u16::from(p.flags & 1 != 0),
                polygon_id,
                other_cell_id: u32::from(other),
                other_portal_id: i16::try_from(p.other_portal).unwrap_or(-1),
            });
        }
        let k = numbers[&low];
        // A room with no doorway of AC2's has the one its environment was given, which leads back
        // into the room ([`dereth_ac2_convert::cell`]).
        if c.portals.is_empty() {
            if let Some(&polygon_id) = portal_polygons.first() {
                portals.push(CellPortal {
                    flags: 0,
                    polygon_id,
                    other_cell_id: u32::from(k),
                    other_portal_id: 0,
                });
            }
        }
        let r = c.frame.rotation;
        let o = c.frame.origin;
        let mut statics = objects.of_cell(
            &c,
            &|o| v.at.add(o),
            wr,
            ac2,
            pictures,
            ids,
            out,
            max_levels,
        )?;
        statics.extend(lit.remove(&low).unwrap_or_default());
        cells.push(EnvCell {
            id: DataId(u32::from(k)),
            flags: if statics.is_empty() { 0 } else { WITH_STATICS },
            cell_id_repeat: u32::from(k),
            surfaces,
            environment: env,
            cell_struct: 0,
            frame: Frame::new(
                v.at.add(Vec3::new(o.x, o.y, o.z)),
                Quat {
                    w: r.w,
                    x: r.x,
                    y: r.y,
                    z: r.z,
                },
            ),
            portals,
            visible_cells: c
                .visible
                .iter()
                .filter_map(|w| numbers.get(w).copied())
                .collect(),
            static_objects: statics,
            restriction_obj: None,
        });
    }
    // Each cell's list of the cells it sees, made by sight from their shapes rather than taken
    // from AC2's, which can leave out a cell in plain sight.
    rooms::lists_by_sight(&mut cells, out);
    Ok(Made {
        cells_left: lows.len() - kept.len(),
        ac2: v.ac2,
        block: v.block,
        at: v.at,
        cells,
        numbers,
        closed,
        lights,
        lights_left,
    })
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the AC2 world's dungeons)
    use super::*;

    /// A weapon shop is a room of its own with no doorway, AC2 reaching it by a portal object
    /// alone. AC1 holds no point in a cell with no portal, so its room takes one: back into
    /// itself, its polygon one of the room's own, drawn clear.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_room_with_no_doorway_takes_one_back_into_itself() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = statics::world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let v = Vault {
            ac2: (0xFE, 0xFD),
            block: (0xFD, 0xA9),
            at: Vec3::new(CORNER, CORNER, -crate::ac2_world::table::SEA),
        };
        let lows = lows(&wr, v.ac2);
        assert_eq!(lows, [0x0100], "one room");
        let mut shared = Shared::default();
        shared
            .make_environments(
                &[(v.clone(), lows.clone())],
                &wr,
                &ac2,
                &mut pictures,
                &mut ids,
                &mut out,
            )
            .expect("its room");
        let made = make(
            &v,
            &lows,
            &wr,
            &ac2,
            &mut pictures,
            &mut ids,
            &mut out,
            &mut shared,
            1,
        )
        .expect("the shop");
        let room = &made.cells[0];
        assert_eq!(room.portals.len(), 1, "{:?}", room.portals);
        assert_eq!(room.portals[0].other_cell_id, room.id.raw());
    }

    /// The floor under `p` of the statics in `cells`: the highest of their upward-facing collision
    /// polygons under it, as a body let go there falls onto.
    fn floor_under(cells: &[EnvCell], objects: &statics::CellObjects, p: Vec3) -> Option<f32> {
        let mut best: Option<f32> = None;
        for o in cells.iter().flat_map(|c| &c.static_objects) {
            let Some(polys) = objects.collision_of(o.id) else {
                continue;
            };
            for poly in polys {
                let w: Vec<Vec3> = poly
                    .iter()
                    .map(|c| o.frame.origin.add(rooms::turn(o.frame.rotation, *c)))
                    .collect();
                if w.len() < 3 {
                    continue;
                }
                let n = w[1].sub(w[0]).cross(w[2].sub(w[0]));
                if n.z <= 0.0 || n.z * n.z < 0.25 * n.dot(n) {
                    continue;
                }
                // Inside it seen from above, every edge turning the same way about p.
                let inside = (0..w.len()).all(|k| {
                    let (a, b) = (w[k], w[(k + 1) % w.len()]);
                    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) >= 0.0
                });
                if !inside {
                    continue;
                }
                let z = w[0].z - (n.x * (p.x - w[0].x) + n.y * (p.y - w[0].y)) / n.z;
                if z <= p.z && best.is_none_or(|b| z > b) {
                    best = Some(z);
                }
            }
        }
        best
    }

    /// AC2 dresses one cave mesh as bare earth in one dungeon and as an olthoi hive in another, by
    /// the appearance each cell names. Heart of Darkness's cells name the hive's: a tunnel there
    /// draws its walls with the hive's web picture (`0x400007A1`), not the cave's own earth
    /// (`0x400003C8`), on the same environment the cave's own look draws.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_cell_draws_its_mesh_in_the_look_its_appearance_names() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = statics::world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let v = Vault {
            ac2: (0x06, 0xDE),
            block: (0xFE, 0xF1),
            at: Vec3::new(CORNER, CORNER, -crate::ac2_world::table::SEA),
        };
        let tunnel = 0x0109;
        let mut shared = Shared::default();
        let made = make(
            &v,
            &[tunnel],
            &wr,
            &ac2,
            &mut pictures,
            &mut ids,
            &mut out,
            &mut shared,
            1,
        )
        .expect("the tunnel");
        let drawn_from = |list: u32| -> Vec<DataId> {
            shared
                .surfaces
                .iter()
                .filter(|(k, _)| k.1 .1 == list)
                .filter_map(|(_, m)| m.0.map(|(s, _)| s))
                .collect()
        };
        let mesh = wr.cell(0x06, 0xDE, tunnel).expect("the tunnel").mesh.0;
        let (env, own, ..) = shared.environments[&mesh].clone().expect("its environment");
        let cell = &made.cells[0];
        assert_eq!(cell.environment, env);
        let web = drawn_from(0x4000_07A1);
        let earth = drawn_from(0x4000_03C8);
        assert!(
            cell.surfaces.iter().any(|s| web.contains(s)),
            "{:?}",
            cell.surfaces
        );
        assert!(
            !cell.surfaces.iter().any(|s| earth.contains(s)),
            "{:?}",
            cell.surfaces
        );
        assert!(own.iter().any(|s| earth.contains(s)), "{own:?}");
        assert_eq!(cell.surfaces.len(), own.len());
    }

    /// Heart of Darkness's walls repeat their 1024-texel hive pictures every 6 to 20 m. Its cells
    /// draw each at AC2's own size, as AC2 does: a quarter of that smears across the walls.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_dungeon_cell_draws_its_pictures_at_ac2s_own_size() {
        use dereth_assets::{Decode, RenderSurface, Surface, SurfaceTexture};
        let dir = auberean_dat::testing::require_target_install();
        let wr = statics::world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let v = Vault {
            ac2: (0x06, 0xDE),
            block: (0xFE, 0xF1),
            at: Vec3::new(CORNER, CORNER, -crate::ac2_world::table::SEA),
        };
        let arrival = 0x0269;
        let mut shared = Shared::default();
        let made = make(
            &v,
            &[arrival],
            &wr,
            &ac2,
            &mut pictures,
            &mut ids,
            &mut out,
            &mut shared,
            1,
        )
        .expect("the arrival");
        assert_eq!(ac2.levels(0x4000_07A1)[0], (1024, 1024), "the hive's web");
        let side = |s: DataId| -> Option<u32> {
            let surface = Surface::decode_payload(s, out.0.get(&s)?).ok()?;
            let t = surface.orig_texture_id?;
            let texture = SurfaceTexture::decode_payload(t, out.0.get(&t)?).ok()?;
            let r = *texture.source_levels.first()?;
            let image = RenderSurface::decode_payload(r, out.0.get(&r)?).ok()?;
            Some(image.width.max(image.height))
        };
        let sides: Vec<Option<u32>> = made.cells[0].surfaces.iter().map(|&s| side(s)).collect();
        assert!(
            sides.iter().flatten().count() >= 3,
            "its walls and floor: {sides:?}"
        );
        assert!(
            sides.iter().flatten().all(|&s| s == 1024),
            "each at AC2's own size: {sides:?}"
        );
    }

    /// A dungeon piece is carried in every look AC2's dungeons dress their kits in, so a world
    /// builder dresses a new room in one with no AC2 files: Heart of Darkness's tunnel in the olthoi
    /// hive's look is the very list its own cell draws, each look's list holds a surface for each
    /// slot of its environment and ends with the same clear one, and a look that changes none of a
    /// cave's materials (the castle's human halls) gives no line.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_dungeon_piece_carries_every_look_its_kit_is_dressed_in() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = statics::world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let v = Vault {
            ac2: (0x06, 0xDE),
            block: (0xFE, 0xF1),
            at: Vec3::new(CORNER, CORNER, -crate::ac2_world::table::SEA),
        };
        let tunnel = 0x0109;
        let mut shared = Shared::default();
        let made = make(
            &v,
            &[tunnel],
            &wr,
            &ac2,
            &mut pictures,
            &mut ids,
            &mut out,
            &mut shared,
            1,
        )
        .expect("the tunnel");
        let mesh = wr.cell(0x06, 0xDE, tunnel).expect("the tunnel").mesh.0;
        let own = shared.environments[&mesh]
            .clone()
            .expect("its environment")
            .1;
        let rows = shared
            .every_look(
                &[(mesh, own.clone())],
                &wr,
                &ac2,
                &mut pictures,
                &mut ids,
                &mut out,
            )
            .expect("its looks");
        let hive = rows
            .iter()
            .find(|(m, k, _)| *m == mesh && *k == 0x4100_0026)
            .expect("the olthoi hive's look");
        assert_eq!(hive.2, made.cells[0].surfaces);
        for (_, key, surfaces) in &rows {
            assert!(DUNGEON_LOOKS.contains(key), "{key:08X}");
            assert_eq!(surfaces.len(), own.len(), "{key:08X}");
            assert_eq!(surfaces.last(), own.last(), "{key:08X}");
            assert_ne!(*surfaces, own, "{key:08X}");
        }
        assert!(!rows.iter().any(|(_, k, _)| *k == 0x4100_002B), "{rows:?}");
    }

    /// The Chaos Plane is built of the objects AC2 places in its cells: islands in a void, its
    /// cells' own meshes holding nothing but their doorways. Each cell takes its objects as
    /// statics, colliding as they do in AC2, so a body let go where AC2 stands the plane's
    /// portals lands on the island under it.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_dungeon_built_of_its_cells_objects_stands_on_their_floors() {
        let dir = auberean_dat::testing::require_target_install();
        let wr = statics::world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let v = Vault {
            ac2: (0x04, 0xB5),
            block: (0xFE, 0xB3),
            at: Vec3::new(CORNER, CORNER, -crate::ac2_world::table::SEA),
        };
        let lows = lows(&wr, v.ac2);
        let mut shared = Shared::default();
        let dungeon = [(v.clone(), lows.clone())];
        shared
            .make_environments(&dungeon, &wr, &ac2, &mut pictures, &mut ids, &mut out)
            .expect("its rooms");
        let made = make(
            &v,
            &lows,
            &wr,
            &ac2,
            &mut pictures,
            &mut ids,
            &mut out,
            &mut shared,
            1,
        )
        .expect("the dungeon");
        // The portals up, to the Eidolon and to the Shadow, where they stand in the converted
        // block.
        for at in [
            Vec3::new(15.91, 15.95, 87.55),
            Vec3::new(66.5, -3.53, 146.15),
            Vec3::new(34.85, 66.62, 145.95),
        ] {
            let floor = floor_under(
                &made.cells,
                &shared.objects,
                at.add(Vec3::new(0.0, 0.0, 2.0)),
            );
            assert!(
                floor.is_some_and(|f| (f - at.z).abs() < 0.5),
                "a body let go at {at:?} lands on {floor:?}"
            );
        }
    }

    /// The Forge's lamps hang in the air under beams of fire, objects AC2 stands with them that
    /// draw nothing but their particles. Each stands in the converted cell where AC2 stands it, a
    /// static whose script starts its particles, and none gives a light of its own: the cell's
    /// lights are the ones AC2 lists.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_cells_object_drawing_only_particles_plays_them_where_ac2_stands_it() {
        use dereth_assets::hook::HookData;
        use dereth_assets::{Decode, PhysicsScript, Setup};
        let dir = auberean_dat::testing::require_target_install();
        let wr = statics::world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut ids, mut out, mut pictures) =
            (Ids::default(), Records::default(), Pictures::default());
        let v = Vault {
            ac2: (0x07, 0xB8),
            block: (0xFD, 0x0C),
            at: Vec3::new(CORNER, CORNER, -crate::ac2_world::table::SEA),
        };
        let forge = 0x0100;
        let mut shared = Shared::default();
        let dungeon = [(v.clone(), vec![forge])];
        shared
            .make_environments(&dungeon, &wr, &ac2, &mut pictures, &mut ids, &mut out)
            .expect("its room");
        let made = make(
            &v,
            &[forge],
            &wr,
            &ac2,
            &mut pictures,
            &mut ids,
            &mut out,
            &mut shared,
            1,
        )
        .expect("the forge");
        let cell = wr.cell(0x07, 0xB8, forge).expect("the forge");
        let fires: Vec<Vec3> = cell
            .entities
            .iter()
            .flat_map(|g| g.entities.iter())
            .filter(|e| matches!(e.object, Some(0x4700_04BC | 0x4700_3C66)))
            .filter_map(|e| e.offset.as_ref())
            .map(|o| {
                let p = o.frame.origin;
                v.at.add(Vec3::new(p.x, p.y, p.z))
            })
            .collect();
        assert_eq!(fires.len(), 17, "the forge's fires");
        let plays_particles = |o: &ObjectEntry| {
            let Some(setup) = out
                .0
                .get(&o.id)
                .and_then(|b| Setup::decode_payload(o.id, b).ok())
            else {
                return false;
            };
            let script = setup.default_script_id;
            setup.lights.is_empty()
                && out
                    .0
                    .get(&script)
                    .and_then(|b| PhysicsScript::decode_payload(script, b).ok())
                    .is_some_and(|s| {
                        s.script_data
                            .iter()
                            .any(|st| matches!(st.hook.data, HookData::CreateParticle(_)))
                    })
        };
        for at in fires {
            assert!(
                made.cells[0].static_objects.iter().any(|o| {
                    let d = o.frame.origin.sub(at);
                    d.dot(d) < 1e-6 && plays_particles(o)
                }),
                "a static playing particles at {at:?}"
            );
        }
    }

    #[test]
    fn a_vault_line_names_both_blocks_and_where_the_corner_goes() {
        let v = parse_list("# Arwic\n00DE 6E8F 69.8 243.9 -11.7\n").unwrap();
        assert_eq!(
            v,
            [Vault {
                ac2: (0x00, 0xDE),
                block: (0x6E, 0x8F),
                at: Vec3::new(69.8, 243.9, -11.7),
            }]
        );
        assert!(parse_list("00DE 6E8F 1 2").is_err());
    }

    /// Every AC2 block's cells no building takes are a dungeon: one the list names goes where it
    /// says, every other under the next free AC1 block, its corner in and lowered as the land is,
    /// and a block whose cells a building takes every one of is none.
    #[test]
    fn every_ac2_dungeon_goes_where_the_list_says_or_under_the_next_free_block() {
        let arwic = Vault {
            ac2: (0x00, 0xDE),
            block: (0x6E, 0x8F),
            at: Vec3::new(69.8, 135.0, -16.7),
        };
        let blocks = vec![
            ((0x00, 0xDE), vec![0x0100, 0x0101]),
            ((0x06, 0xF2), vec![0x0100, 0x0101, 0x0102]),
            ((0x5C, 0x8D), vec![0x0100, 0x0101]),
            ((0x07, 0x00), vec![0x0100]),
        ];
        let taken = BTreeMap::from([
            ((0x06, 0xF2), std::collections::BTreeSet::from([0x0101])),
            (
                (0x5C, 0x8D),
                std::collections::BTreeSet::from([0x0100, 0x0101]),
            ),
        ]);
        let mut free = [(0xFE, 0x00), (0xFE, 0x01)].into_iter();
        let placed = place(
            blocks.into_iter(),
            &taken,
            std::slice::from_ref(&arwic),
            &mut free,
        )
        .unwrap();
        let lowered = Vec3::new(CORNER, CORNER, -crate::ac2_world::table::SEA);
        assert_eq!(
            placed,
            [
                (arwic, vec![0x0100, 0x0101]),
                (
                    Vault {
                        ac2: (0x06, 0xF2),
                        block: (0xFE, 0x00),
                        at: lowered
                    },
                    vec![0x0100, 0x0102]
                ),
                (
                    Vault {
                        ac2: (0x07, 0x00),
                        block: (0xFE, 0x01),
                        at: lowered
                    },
                    vec![0x0100]
                ),
            ]
        );
        // No free block left for a dungeon is refused.
        let mut none = std::iter::empty();
        assert!(place(
            vec![((0x07, 0x00), vec![0x0100])].into_iter(),
            &BTreeMap::new(),
            &[],
            &mut none
        )
        .is_err());
    }
}
