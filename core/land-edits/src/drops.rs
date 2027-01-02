//! Copies of retail's buildings and dungeons placed in a landblock: each with its rooms, which get
//! numbers of their own, and what stands in them.

use std::collections::{BTreeMap, BTreeSet};

use dereth_assets::world::{
    BuildInfo, BuildingPortal, CellLandblock, CellPortal, EnvCell, LandblockInfo, ObjectEntry,
};
use dereth_assets::{Decode, Region};
use dereth_pack::error::{Error, Loc};
use dereth_pack::{Dialect, Lock};
use dereth_primitives::{DataId, EraId, Frame, Vec3};

use crate::cells::carried;
use crate::grid::{ground, outdoor_cell, quat_of};
use crate::land::cell_symbol;
use crate::named::Located;
use crate::rooms::{self, Level, Site};
use crate::rows::{AddBuilding, AddDungeon, Furnished, Height};
use crate::symbol::Kind;

/// The name of room `k` of dropped building `name`: its rooms are counted over the drop's
/// buildings in order, each one's in ascending order of its template's numbers.
#[must_use]
pub fn room_name(name: &str, k: usize) -> String {
    format!("{name}-room-{k:03}")
}

/// A retail building as a copy reads it.
#[derive(Clone, Debug)]
pub struct Template {
    pub site: Site,
    pub building: BuildInfo,
    /// Its rooms, by number.
    pub rooms: BTreeMap<u16, EnvCell>,
    /// The ground's height under its origin, as its landblock's terrain makes it.
    pub ground: Option<f32>,
}

impl Template {
    /// The building at `site` of the files `read` reads (cell-file records by id, in the layout
    /// of the files of `era`); `region` makes the ground under it.
    ///
    /// # Errors
    /// No such building.
    pub fn read(
        read: &dyn Fn(u32) -> Option<Vec<u8>>,
        site: Site,
        region: Option<&Region>,
        era: EraId,
    ) -> Result<Self, String> {
        let first = u32::from(site.landblock) << 16;
        let info = read(first | 0xFFFE)
            .and_then(|b| LandblockInfo::decode_payload_for(era, DataId(first | 0xFFFE), &b).ok())
            .ok_or_else(|| format!("landblock {:04X} has no buildings", site.landblock))?;
        let building = info.buildings.get(site.index).cloned().ok_or_else(|| {
            format!(
                "landblock {:04X} has {} building(s); there is no {}",
                site.landblock,
                info.buildings.len(),
                site.index
            )
        })?;
        let wanted: BTreeSet<u16> = building
            .portals
            .iter()
            .flat_map(|p| p.stab_list.iter().copied().chain([p.other_cell_id]))
            .collect();
        let rooms: BTreeMap<u16, EnvCell> = wanted
            .into_iter()
            .filter_map(|n| {
                let id = first | u32::from(n);
                let c = EnvCell::decode_payload_for(era, DataId(id), &read(id)?).ok()?;
                Some((n, c))
            })
            .collect();
        let ground = region.and_then(|r| {
            let id = first | 0xFFFF;
            let land = CellLandblock::decode_payload_for(era, DataId(id), &read(id)?).ok()?;
            let o = building.frame.origin;
            Some(ground(
                &land,
                r,
                site.landblock,
                o.x.clamp(0.0, 191.99),
                o.y.clamp(0.0, 191.99),
            ))
        });
        Ok(Self {
            site,
            building,
            rooms,
            ground,
        })
    }

    /// How high its origin stands over the ground under it.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.ground
            .map_or(0.0, |g| self.building.frame.origin.z - g)
    }

    fn shape(&self) -> rooms::Shape {
        let rooms: BTreeSet<u16> = self.rooms.keys().copied().collect();
        rooms::shape(&self.building, &self.rooms, &rooms)
    }
}

/// A building copied: its entry, its rooms by their new numbers, and how many ways out of the
/// rooms into other cells were shut.
#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub building: BuildInfo,
    pub rooms: BTreeMap<u16, EnvCell>,
    pub shut: usize,
}

/// `list` with every number `renumber` holds renumbered and the rest left out, in ascending
/// order when `list` was.
fn renumbered(list: &[u16], renumber: &BTreeMap<u16, u16>) -> Vec<u16> {
    let mut out: Vec<u16> = list
        .iter()
        .filter_map(|c| renumber.get(c))
        .copied()
        .collect();
    if list.is_sorted() {
        out.sort_unstable();
    }
    out
}

/// `t` copied into landblock `lb`, standing at `to`: its rooms numbered `numbers` (one for each,
/// in ascending order of their numbers), furnished with the statics of `furniture`'s rooms (the
/// template itself, a copy of it laid out the same way, or none).
///
/// # Errors
/// A count of numbers that is not the rooms', a doorway into no room, a furniture's copy laid
/// out otherwise.
pub fn copy(
    t: &Template,
    furniture: Option<&Template>,
    lb: u16,
    numbers: &[u16],
    to: &Frame,
) -> Result<Copied, String> {
    let from = t.building.frame;
    if numbers.len() != t.rooms.len() {
        return Err(format!(
            "{} has {} room(s); {} are numbered",
            t.site,
            t.rooms.len(),
            numbers.len()
        ));
    }
    let renumber: BTreeMap<u16, u16> = t
        .rooms
        .keys()
        .copied()
        .zip(numbers.iter().copied())
        .collect();
    // Each room's portals kept, old place to new: those to the outdoors and to the rooms.
    let mut kept: BTreeMap<u16, BTreeMap<i16, i16>> = BTreeMap::new();
    let mut shut = 0;
    for (n, c) in &t.rooms {
        let mut map = BTreeMap::new();
        for (i, p) in c.portals.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)] // a cell's number is 16 bits
            let room = renumber.contains_key(&(p.other_cell_id as u16));
            if p.flags & 4 != 0 || room {
                if let (Ok(from), Ok(to)) = (i16::try_from(i), i16::try_from(map.len())) {
                    map.insert(from, to);
                }
            } else {
                shut += 1;
            }
        }
        kept.insert(*n, map);
    }
    // The furniture, carried to its room's copy.
    let mut statics: BTreeMap<u16, Vec<ObjectEntry>> = BTreeMap::new();
    if let Some(f) = furniture {
        let carry = |o: &ObjectEntry| ObjectEntry {
            id: o.id,
            frame: carried(&o.frame, &f.building.frame, to),
        };
        if f.site == t.site {
            for (n, c) in &t.rooms {
                statics.insert(*n, c.static_objects.iter().map(carry).collect());
            }
        } else {
            let (a, b) = (f.shape(), t.shape());
            let map = rooms::matching(&a, &b, Level::Geometry).ok_or_else(|| {
                format!(
                    "{} is not laid out as {} is: its furniture does not fit",
                    f.site, t.site
                )
            })?;
            for (i, r) in a.rooms.iter().enumerate() {
                let into = b.rooms[map[i]].number;
                statics.insert(
                    into,
                    f.rooms[&r.number]
                        .static_objects
                        .iter()
                        .map(carry)
                        .collect(),
                );
            }
        }
    }
    let mut rooms = BTreeMap::new();
    for (n, c) in &t.rooms {
        let new = renumber[n];
        let id = (u32::from(lb) << 16) | u32::from(new);
        let portals = c
            .portals
            .iter()
            .enumerate()
            .filter(|(i, _)| i16::try_from(*i).is_ok_and(|i| kept[n].contains_key(&i)))
            .map(|(_, p)| {
                if p.flags & 4 != 0 {
                    return *p;
                }
                #[allow(clippy::cast_possible_truncation)] // a cell's number is 16 bits
                let other = p.other_cell_id as u16;
                CellPortal {
                    other_cell_id: u32::from(renumber[&other]),
                    other_portal_id: kept[&other]
                        .get(&p.other_portal_id)
                        .copied()
                        .unwrap_or(p.other_portal_id),
                    ..*p
                }
            })
            .collect();
        let static_objects = statics.remove(n).unwrap_or_default();
        rooms.insert(
            new,
            EnvCell {
                id: DataId(id),
                flags: (c.flags & !(2 | 8)) | if static_objects.is_empty() { 0 } else { 2 },
                cell_id_repeat: id,
                surfaces: c.surfaces.clone(),
                environment: c.environment,
                cell_struct: c.cell_struct,
                frame: carried(&c.frame, &from, to),
                portals,
                visible_cells: renumbered(&c.visible_cells, &renumber),
                static_objects,
                restriction_obj: None,
            },
        );
    }
    let mut doorways = Vec::new();
    for p in &t.building.portals {
        let Some(n) = renumber.get(&p.other_cell_id) else {
            return Err(format!(
                "a doorway of {} leads into cell {:04X}, which is none of its rooms",
                t.site, p.other_cell_id
            ));
        };
        doorways.push(BuildingPortal {
            flags: p.flags,
            other_cell_id: *n,
            other_portal_id: kept[&p.other_cell_id]
                .get(&p.other_portal_id)
                .copied()
                .unwrap_or(p.other_portal_id),
            stab_list: renumbered(&p.stab_list, &renumber),
        });
    }
    Ok(Copied {
        building: BuildInfo {
            id: t.building.id,
            frame: *to,
            num_leaves: t.building.num_leaves,
            portals: doorways,
        },
        rooms,
        shut,
    })
}

/// A drop copied, ready to place in its landblock: its row, its buildings' entries (none for a
/// copied dungeon), its rooms by their numbers and their names, and for a house, the entries of
/// the landblock's restriction table (a land cell, or 0 for the whole landblock, and the house
/// that holds it) and the id each house spawn's symbol was given.
#[derive(Clone, Debug)]
pub struct Dropped {
    pub at: Loc,
    pub name: String,
    pub buildings: Vec<BuildInfo>,
    pub rooms: BTreeMap<u16, EnvCell>,
    pub names: BTreeMap<String, u16>,
    pub shut: usize,
    pub restrictions: Vec<(u32, u32)>,
    pub houses: Vec<(String, u32)>,
}

/// The summary line of drop `d` in landblock `lb`.
#[must_use]
pub fn summary(lb: u16, d: &Dropped) -> String {
    let shut = if d.shut > 0 {
        format!(", {} way(s) into other cells shut", d.shut)
    } else {
        String::new()
    };
    let house = if d.houses.is_empty() {
        ""
    } else {
        ", a house players can buy"
    };
    if d.buildings.is_empty() {
        format!(
            "{lb:04X}: dungeon {} copied with {} cell(s){shut}{house}",
            d.name,
            d.rooms.len()
        )
    } else {
        format!(
            "{lb:04X}: building {} dropped with {} room(s){shut}{house}",
            d.name,
            d.rooms.len()
        )
    }
}

/// How many buckets a restriction table made new has, as every retail one does.
const BUCKETS: u32 = 8;

/// `info`'s restriction table with each of `entries` (a cell, or 0 for the whole landblock, and
/// the house that holds it) in it: an entry for the same cell replaced, and a table made when it
/// has none. A new entry goes after the last of its bucket's, the table's entries kept in bucket
/// order.
pub fn restrict(info: &mut LandblockInfo, entries: &[(u32, u32)]) {
    if entries.is_empty() {
        return;
    }
    let table = info
        .restrictions
        .get_or_insert_with(|| dereth_assets::world::RestrictionTable {
            buckets: BUCKETS,
            entries: Vec::new(),
        });
    if table.buckets == 0 {
        table.buckets = BUCKETS;
    }
    let buckets = table.buckets;
    for (cell, house) in entries {
        if let Some(e) = table.entries.iter_mut().find(|(c, _)| c == cell) {
            e.1 = *house;
            continue;
        }
        let bucket = cell % buckets;
        let at = table
            .entries
            .iter()
            .rposition(|(c, _)| c % buckets <= bucket)
            .map_or(0, |i| i + 1);
        table.entries.insert(at, (*cell, *house));
    }
    info.pack_mask |= 1;
}

/// A drop's row read with its templates and its furniture.
#[derive(Clone, Debug)]
pub struct Prepared<'a> {
    row: &'a Located<AddBuilding>,
    templates: Vec<Template>,
    furniture: Vec<Option<Template>>,
}

/// The templates and furniture of `row`, as `read` reads the files of `era` under the packs.
pub fn prepare<'a>(
    row: &'a Located<AddBuilding>,
    read: &dyn Fn(u32) -> Option<Vec<u8>>,
    region: Option<&Region>,
    era: EraId,
) -> Result<Prepared<'a>, Error> {
    let d = &row.item;
    let fail = |why: String| Error::source(&row.at, format!("building {}: {why}", d.name));
    let mut templates = Vec::new();
    for (site, model) in d.templates.iter().zip(&d.models) {
        if templates.iter().any(|t: &Template| t.site == *site) {
            return Err(fail(format!("it names {site} twice")));
        }
        let t = Template::read(read, *site, region, era).map_err(fail)?;
        if t.building.id != *model {
            return Err(fail(format!(
                "{site} is {:#010X}, not {:#010X}",
                t.building.id.raw(),
                model.raw()
            )));
        }
        templates.push(t);
    }
    let furniture = match &d.furnished {
        Furnished::Template => templates.iter().cloned().map(Some).collect(),
        Furnished::Bare => vec![None; templates.len()],
        Furnished::Like(sites) => sites
            .iter()
            .zip(&d.models)
            .map(|(site, model)| {
                let f = Template::read(read, *site, region, era).map_err(fail)?;
                if f.building.id == *model {
                    Ok(Some(f))
                } else {
                    Err(fail(format!(
                        "its furniture's {site} is {:#010X}, not {:#010X}",
                        f.building.id.raw(),
                        model.raw()
                    )))
                }
            })
            .collect::<Result<_, _>>()?,
    };
    Ok(Prepared {
        row,
        templates,
        furniture,
    })
}

/// An instance symbol of landblock `lb`, as the lockfile keeps it: `pack:name@XXYY`.
#[must_use]
pub fn instance_symbol(name: &str, lb: u16) -> String {
    format!("{name}@{lb:04X}")
}

/// The id lock `lock` holds for house spawn `name` (in full) of landblock `lb`.
fn house_guid<D: Dialect<Kind = Kind>>(lock: &Lock<D>, name: &str, lb: u16) -> Option<u32> {
    lock.get(Kind::Guid, &instance_symbol(name, lb))
}

/// `cells` belonging to house `guid`.
fn restrict_cells<'a>(cells: impl Iterator<Item = &'a mut EnvCell>, guid: u32) {
    for c in cells {
        c.restriction_obj = Some(guid);
        c.flags |= 8;
    }
}

impl Prepared<'_> {
    /// The cell symbol of each of its rooms in landblock `lb`, as the lockfile keeps them.
    pub fn room_symbols(&self, lb: u16) -> Vec<String> {
        let n: usize = self.templates.iter().map(|t| t.rooms.len()).sum();
        (0..n)
            .map(|k| cell_symbol(&room_name(&self.row.item.name, k), lb))
            .collect()
    }

    /// Every symbol it numbers in landblock `lb`: its rooms' cells, and its houses' and other
    /// spawns'.
    pub fn symbols(&self, lb: u16) -> Vec<(Kind, String)> {
        let d = &self.row.item;
        self.room_symbols(lb)
            .into_iter()
            .map(|s| (Kind::Cell, s))
            .chain(
                d.house
                    .iter()
                    .chain(&d.spawns)
                    .map(|h| (Kind::Guid, instance_symbol(h, lb))),
            )
            .collect()
    }

    /// Its copies in landblock `lb`, their rooms numbered as `lock` holds them; `ground_z` is the
    /// ground there.
    pub fn copy<D: Dialect<Kind = Kind>>(
        &self,
        lb: u16,
        lock: &Lock<D>,
        ground_z: &dyn Fn(f32, f32) -> f32,
    ) -> Result<Dropped, Error> {
        let d = &self.row.item;
        let fail = |why: String| Error::source(&self.row.at, format!("building {}: {why}", d.name));
        let first = &self.templates[0];
        let z = match d.at.z {
            Height::At(z) => z,
            Height::Ground => ground_z(d.at.x, d.at.y) + first.height(),
        };
        let to = Frame::new(Vec3::new(d.at.x, d.at.y, z), quat_of(d.rotation));
        let symbols = self.room_symbols(lb);
        let mut out = Dropped {
            at: self.row.at.clone(),
            name: d.name.clone(),
            buildings: Vec::new(),
            rooms: BTreeMap::new(),
            names: BTreeMap::new(),
            shut: 0,
            restrictions: Vec::new(),
            houses: Vec::new(),
        };
        let mut k = 0;
        for (member, (t, f)) in self.templates.iter().zip(&self.furniture).enumerate() {
            let mut numbers = Vec::new();
            for _ in 0..t.rooms.len() {
                let n = lock
                    .get(Kind::Cell, &symbols[k])
                    .and_then(|id| u16::try_from(id & 0xFFFF).ok())
                    .ok_or_else(|| fail(format!("its room {k} was not numbered")))?;
                out.names.insert(room_name(&d.name, k), n);
                numbers.push(n);
                k += 1;
            }
            let at = carried(&t.building.frame, &first.building.frame, &to);
            let mut c = copy(t, f.as_ref(), lb, &numbers, &at).map_err(fail)?;
            // A house's: its rooms and the land cell holding its origin belong to its spawn.
            if let Some(h) = d.house.get(member) {
                let guid = house_guid(lock, h, lb)
                    .ok_or_else(|| fail(format!("its house {h} was not numbered")))?;
                restrict_cells(c.rooms.values_mut(), guid);
                let o = at.origin;
                out.restrictions
                    .push(((u32::from(lb) << 16) | outdoor_cell(o.x, o.y), guid));
                out.houses.push((instance_symbol(h, lb), guid));
            }
            out.buildings.push(c.building);
            out.rooms.extend(c.rooms);
            out.shut += c.shut;
        }
        Ok(out)
    }
}

/// A dungeon copy's row read with its template's cells.
#[derive(Clone, Debug)]
pub struct PreparedDungeon<'a> {
    row: &'a Located<AddDungeon>,
    cells: BTreeMap<u16, EnvCell>,
}

/// The template's cells of dungeon copy `row`, as `read` reads the files of `era` under the
/// packs.
pub fn prepare_dungeon<'a>(
    row: &'a Located<AddDungeon>,
    read: &dyn Fn(u32) -> Option<Vec<u8>>,
    era: EraId,
) -> Result<PreparedDungeon<'a>, Error> {
    let d = &row.item;
    let cells = rooms::read_cells(read, d.template, era);
    if cells.is_empty() {
        return Err(Error::source(
            &row.at,
            format!(
                "dungeon {}: landblock {:04X} has no cells to copy",
                d.name, d.template
            ),
        ));
    }
    if cells.values().any(|c| c.flags & 1 != 0) {
        return Err(Error::source(
            &row.at,
            format!(
                "dungeon {}: landblock {:04X} holds a building's rooms, not a dungeon",
                d.name, d.template
            ),
        ));
    }
    Ok(PreparedDungeon { row, cells })
}

impl PreparedDungeon<'_> {
    /// Every symbol it numbers in landblock `lb`: its cells, and its house's and other spawns'.
    pub fn symbols(&self, lb: u16) -> Vec<(Kind, String)> {
        let d = &self.row.item;
        (0..self.cells.len())
            .map(|k| (Kind::Cell, cell_symbol(&room_name(&d.name, k), lb)))
            .chain(
                d.house
                    .iter()
                    .chain(&d.spawns)
                    .map(|h| (Kind::Guid, instance_symbol(h, lb))),
            )
            .collect()
    }

    /// Its copy in landblock `lb`, its cells numbered as `lock` holds them: each in its
    /// template's place, with its statics.
    pub fn copy<D: Dialect<Kind = Kind>>(&self, lb: u16, lock: &Lock<D>) -> Result<Dropped, Error> {
        let d = &self.row.item;
        let fail = |why: String| Error::source(&self.row.at, format!("dungeon {}: {why}", d.name));
        let mut names = BTreeMap::new();
        let mut numbers = Vec::new();
        for k in 0..self.cells.len() {
            let name = room_name(&d.name, k);
            let n = lock
                .get(Kind::Cell, &cell_symbol(&name, lb))
                .and_then(|id| u16::try_from(id & 0xFFFF).ok())
                .ok_or_else(|| fail(format!("its cell {k} was not numbered")))?;
            names.insert(name, n);
            numbers.push(n);
        }
        let still = Frame::new(Vec3::ZERO, dereth_primitives::Quat::new(1.0, 0.0, 0.0, 0.0));
        let t = Template {
            site: Site {
                landblock: d.template,
                index: usize::MAX,
            },
            building: BuildInfo {
                id: DataId(0),
                frame: still,
                num_leaves: 0,
                portals: Vec::new(),
            },
            rooms: self.cells.clone(),
            ground: None,
        };
        let mut c = copy(&t, Some(&t), lb, &numbers, &still).map_err(fail)?;
        // It stands where its template does: each frame as the template writes it.
        for (n, new) in self.cells.keys().zip(&numbers) {
            if let (Some(from), Some(to)) = (self.cells.get(n), c.rooms.get_mut(new)) {
                to.frame = from.frame;
                to.static_objects.clone_from(&from.static_objects);
            }
        }
        let mut out = Dropped {
            at: self.row.at.clone(),
            name: d.name.clone(),
            buildings: Vec::new(),
            rooms: BTreeMap::new(),
            names,
            shut: c.shut,
            restrictions: Vec::new(),
            houses: Vec::new(),
        };
        // A house's: every cell, and the whole landblock, belong to its spawn.
        if let Some(h) = &d.house {
            let guid = house_guid(lock, h, lb)
                .ok_or_else(|| fail(format!("its house {h} was not numbered")))?;
            restrict_cells(c.rooms.values_mut(), guid);
            out.restrictions.push((0, guid));
            out.houses.push((instance_symbol(h, lb), guid));
        }
        out.rooms = c.rooms;
        Ok(out)
    }
}

/// Whether point `(x, y)` (landblock meters) is in the landblock.
#[must_use]
pub fn inside(x: f32, y: f32) -> bool {
    (0.0..192.0).contains(&x) && (0.0..192.0).contains(&y)
}

/// Why building `name`'s entries `new` cannot stand in landblock `lb`, when one's origin is
/// outside it or in a land cell that holds one of `info`'s buildings already.
///
/// # Errors
/// That reason, in plain words.
pub fn check_sites(
    lb: u16,
    name: &str,
    info: &LandblockInfo,
    new: &[BuildInfo],
) -> Result<(), String> {
    match site_refusal(info, new) {
        None => Ok(()),
        Some((k, None)) => {
            let o = new[k].frame.origin;
            Err(format!(
                "building {name} would stand at ({:.1}, {:.1}), outside landblock {lb:04X}: its \
                 origin must be within 0 to 192 meters each way",
                o.x, o.y
            ))
        }
        Some((k, Some(i))) => {
            let o = new[k].frame.origin;
            let model = info
                .buildings
                .get(i)
                .or_else(|| new.get(i - info.buildings.len()))
                .map_or(0, |b| b.id.raw());
            Err(format!(
                "building {name} would stand at ({:.1}, {:.1}), in the land cell of landblock \
                 {lb:04X} that building {i} ({model:#010X}) stands in: the client draws only one \
                 building in each 24-meter land cell",
                o.x, o.y
            ))
        }
    }
}

/// The first of the entries `new` that cannot stand where it is among `info`'s buildings, and
/// why: its origin outside the landblock (`None`), or in the land cell building `i` stands in
/// (`Some(i)`, `new`'s own counted after `info`'s).
#[must_use]
pub fn site_refusal(info: &LandblockInfo, new: &[BuildInfo]) -> Option<(usize, Option<usize>)> {
    let mut held: Vec<(usize, &BuildInfo)> = info.buildings.iter().enumerate().collect();
    let base = info.buildings.len();
    for (k, b) in new.iter().enumerate() {
        let o = b.frame.origin;
        if !inside(o.x, o.y) {
            return Some((k, None));
        }
        let cell = rooms::land_cell(o.x, o.y);
        if let Some((i, _)) = held
            .iter()
            .find(|(_, h)| rooms::land_cell(h.frame.origin.x, h.frame.origin.y) == cell)
        {
            return Some((k, Some(*i)));
        }
        held.push((base + k, b));
    }
    None
}
