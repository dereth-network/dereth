//! The checks a world's records must pass before a client sees them.
//!
//! The retail client has no defenses against a record that decodes badly or names something that
//! is not there, so every build, every bake and anyone who asks ([`validate`]) runs these:
//!
//! 1. **Decode:** every record decodes with Dereth's own decoders in the layout of its era's
//!    files, the cursor on its end, and the kinds a world builder writes encode back to the same
//!    bytes in that layout.
//! 2. **References:** a landblock's terrain says it has a statics record exactly when it has one;
//!    every static and building names a model (a GfxObj or a Setup) the files hold; a statics
//!    record's cell count names cells its landblock holds, and each building portal and stab
//!    list names one of them; a surface's texture and palette are there; an image
//!    texture's images are pictures the files hold; a paletted picture's palette is there.
//! 3. **Indoor cells:** a cell's number is an indoor cell's (`0x0100` on: the client takes a
//!    lower one for an outdoor cell); its environment, and the piece of it the cell is, are there
//!    (the client builds the cell from them as it loads it, and fails without them). And of a
//!    cell the world makes or changes, each cell its portals lead to and its visible list names
//!    is an indoor cell the files hold, unless the cell beneath the world ([`Under`], else the
//!    files) named it already. The client passes such a name by: it follows no portal and draws
//!    no visible-list entry to a cell that is not there. So the files' own are no fault of a
//!    world's, and the files from before Throne of Destiny have a dungeon twice over that names
//!    cells they do not hold.
//!
//! And two warnings, which stop nothing:
//!
//! - a static the world places or moves that stands inside a building ([`crate::footprint`]),
//!   drawn in its walls and in the way of whoever walks in. The base's own statics are never
//!   warned of: retail stands 1,658 of them inside its buildings on purpose; nor are those of the
//!   layer the world is built over ([`Under`]), a converted land's among them. Nor is a static
//!   whose model draws nothing (a collision or a light alone, which no retail model is): a
//!   converted land places those where its entrances' shells stand on purpose.
//! - a room the world itself makes or changes whose lights are too many: the client lights a room
//!   from the lights standing in it and in every room it sees, the [`LIGHT_POOL`] nearest the room
//!   kept, so a room that sees more loses some, by distance. Retail's own rooms go past it (7.8%
//!   of them), and so do a converted land's, so a room the layer under the world holds as it is
//!   (the base files, and the land or other imports the world is built over, [`Under`]) is never
//!   warned of. A landblock's crowded rooms make one warning, with their count.
//!
//! The checks are calibrated on retail: over the end-of-retail files and over Infiltration's
//! (February 2005) with no overlay every check passes, so a check that fails names a fault in the
//! records, not in the check.

use std::collections::{BTreeMap, BTreeSet};

use dereth_assets::world::{CellLandblock, EnvCell, LandblockInfo, ObjectEntry};
use dereth_assets::{decode_any_in, AssetError, Decode, RenderSurface, Surface, SurfaceTexture};
use dereth_dat::{classify_cell_id, divine_type, ContainerEra, DbType, ModernDat, ITERATION_LIST};
use dereth_primitives::DataId;

use crate::compile::Compiled;
use crate::dats::DatSet;
use crate::footprint::{statics_inside, Environments, Footprints};

/// Which records to check.
#[derive(Clone, Debug)]
pub enum Scope {
    /// Every record of every kind the checks know, in the portal and cell files.
    All,
    /// These records of each file. A deleted one is not checked itself, but the deletions put
    /// every record that could name it in scope.
    Only(BTreeMap<ModernDat, BTreeSet<u32>>),
}

impl Scope {
    /// The records a compiled overlay holds; everything when it deletes anything.
    #[must_use]
    pub fn of(c: &Compiled) -> Self {
        if c.tombstones.values().any(|d| !d.is_empty()) {
            return Self::All;
        }
        Self::Only(
            c.records
                .iter()
                .map(|(t, r)| (*t, r.keys().copied().collect()))
                .collect(),
        )
    }
}

/// What the checks found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// How many records were checked.
    pub checked: usize,
    /// One line for each fault.
    pub problems: Vec<String>,
    /// One line for each thing that is allowed but probably not meant.
    pub warnings: Vec<String>,
}

/// The records the layer a world is built over holds besides the base files (its imports, such as
/// a converted land), by file and id: a record the world holds as this layer does is not the
/// world's own.
pub type Under<'a> = Option<&'a crate::compile::Records>;

/// Whether the finding `line` of these checks is about something the world `c` itself makes or
/// changes, and not the land it is built over: its record, or any of the landblock it is in. A line
/// that names no record is the world's.
#[must_use]
pub fn is_of_world(c: &Compiled, line: &str) -> bool {
    let id = line.strip_prefix("0x").and_then(|l| l.get(..8));
    let Some(id) = id.and_then(|id| u32::from_str_radix(id, 16).ok()) else {
        return true;
    };
    // The line doesn't say which file its record is in.
    let (first, last) = (id & 0xFFFF_0000, id | 0xFFFF);
    c.records.iter().any(|(file, own)| {
        let ids = match file {
            ModernDat::Cell => first..=last,
            _ => id..=id,
        };
        let under = c.imported.get(file);
        own.range(ids).any(|(id, r)| {
            let was = under.and_then(|u| u.get(id));
            was.is_none_or(|u| u.bytes != r.bytes)
        })
    })
}

/// How many static lights the client keeps for the room a player stands in, at its default
/// detail: those standing in the room and in the rooms it sees, the nearest first.
pub const LIGHT_POOL: usize = 40;

/// The kinds the reference checks read, in the portal file.
const PORTAL_KINDS: [DbType; 3] = [
    DbType::Surface,
    DbType::SurfaceTexture,
    DbType::RenderSurface,
];

/// The cells, by their low halves, that cell `c`'s portals lead to (not the outdoors).
fn portal_cells(c: &EnvCell) -> BTreeSet<u32> {
    c.portals
        .iter()
        .filter(|p| p.other_cell_id != 0xFFFF_FFFF)
        .map(|p| p.other_cell_id & 0xFFFF)
        .collect()
}

fn model(id: DataId) -> bool {
    matches!(id.raw() >> 24, 0x01 | 0x02)
}

struct Checker<'a> {
    set: &'a DatSet,
    under: Under<'a>,
    report: Report,
    environments: Environments,
    /// Whether each model read carries a light.
    lit: BTreeMap<u32, bool>,
    /// Whether each model read draws anything.
    drawn: BTreeMap<u32, bool>,
}

impl Checker<'_> {
    fn problem(&mut self, id: u32, why: impl std::fmt::Display) {
        self.report.problems.push(format!("{id:#010X}: {why}"));
    }

    fn warning(&mut self, id: u32, why: impl std::fmt::Display) {
        self.report.warnings.push(format!("{id:#010X}: {why}"));
    }

    fn has_portal(&self, id: DataId) -> bool {
        self.set.has_portal(id)
    }

    fn landblock(&mut self, id: u32, bytes: &[u8]) {
        let era = self.set.era;
        let lb = match CellLandblock::decode_payload_for(era, DataId(id), bytes) {
            Ok(lb) => lb,
            Err(e) => return self.problem(id, format!("does not decode: {e}")),
        };
        if lb.encode_for(era).ok().as_deref() != Some(bytes) {
            self.problem(id, "does not encode back to its own bytes");
        }
        let statics = DataId((id & 0xFFFF_0000) | 0xFFFE);
        let has = self.set.cell.contains(statics);
        // The files from before Throne of Destiny ship a few landblocks with statics their
        // terrain does not name, which the client does not draw: the files' own, and no fault of
        // a world's.
        let shipped = self.set.layout() == ContainerEra::Classic
            && has
            && lb.lbi_exists == 0
            && !self
                .set
                .cell
                .layer()
                .is_some_and(|l| l.touches(DataId(id)) || l.touches(statics));
        if (lb.lbi_exists != 0) != has && !shipped {
            self.problem(
                id,
                if has {
                    "has a statics record, and its terrain says it has none"
                } else {
                    "says it has a statics record, and it has none"
                },
            );
        }
    }

    fn landblock_info(&mut self, id: u32, bytes: &[u8]) {
        let era = self.set.era;
        let info = match LandblockInfo::decode_payload_for(era, DataId(id), bytes) {
            Ok(i) => i,
            Err(e) => return self.problem(id, format!("does not decode: {e}")),
        };
        if info.encode_for(era).ok().as_deref() != Some(bytes) {
            self.problem(id, "does not encode back to its own bytes");
        }
        let terrain = DataId(id | 0xFFFF);
        if !self.set.cell.contains(terrain) {
            self.problem(id, "has no terrain record");
        }
        for (i, o) in info.objects.iter().enumerate() {
            if !model(o.id) || !self.has_portal(o.id) {
                self.problem(
                    id,
                    format!(
                        "static {i} names {:#010X}, not a model the files hold",
                        o.id.raw()
                    ),
                );
            }
        }
        // The cells the count names, from 0x0100 on, are all there. Retail holds cells past the
        // count in some landblocks, which nothing that walks the count reaches.
        let cells = info.num_cells;
        if let Some(missing) = (0..cells)
            .map(|k| (id & 0xFFFF_0000) | (0x0100 + k))
            .find(|c| !self.set.cell.contains(DataId(*c)))
        {
            self.problem(
                id,
                format!("says {cells} cells, and cell {missing:#010X} is not there"),
            );
        }
        let in_range = |c: u16| c >= 0x0100 && u32::from(c) < 0x0100 + cells;
        for (b, bld) in info.buildings.iter().enumerate() {
            if !model(bld.id) || !self.has_portal(bld.id) {
                self.problem(
                    id,
                    format!(
                        "building {b} names {:#010X}, not a model the files hold",
                        bld.id.raw()
                    ),
                );
            }
            for (p, portal) in bld.portals.iter().enumerate() {
                if !in_range(portal.other_cell_id) {
                    self.problem(
                        id,
                        format!(
                            "building {b} portal {p} leads to cell {:#06X}, not one of its {cells}",
                            portal.other_cell_id
                        ),
                    );
                }
                if let Some(s) = portal.stab_list.iter().find(|s| !in_range(**s)) {
                    self.problem(
                        id,
                        format!(
                            "building {b} portal {p} sees cell {s:#06X}, not one of its {cells}"
                        ),
                    );
                }
            }
        }
        self.footprints(id, &info);
        self.lights(id, &info);
    }

    /// Whether model `id` carries a light: a setup with one.
    fn carries_light(&mut self, id: DataId) -> bool {
        if id.raw() >> 24 != 0x02 {
            return false;
        }
        if let Some(l) = self.lit.get(&id.raw()) {
            return *l;
        }
        let lit = self
            .set
            .read_portal(id)
            .and_then(|b| self.set.decode::<dereth_assets::Setup>(id, &b).ok())
            .is_some_and(|s| !s.lights.is_empty());
        self.lit.insert(id.raw(), lit);
        lit
    }

    /// Whether model `id` draws anything: a GfxObj with polygons to draw, or a setup with one
    /// such part. A model that does not decode is taken as drawn.
    fn draws(&mut self, id: DataId) -> bool {
        if let Some(d) = self.drawn.get(&id.raw()) {
            return *d;
        }
        let gfx_draws = |set: &DatSet, g: DataId| {
            set.read_portal(g)
                .and_then(|b| set.decode::<dereth_assets::GfxObj>(g, &b).ok())
                .is_none_or(|o| !o.polygons.is_empty())
        };
        let drawn = if id.raw() >> 24 == 0x02 {
            self.set
                .read_portal(id)
                .and_then(|b| self.set.decode::<dereth_assets::Setup>(id, &b).ok())
                .is_none_or(|s| s.parts.iter().any(|p| gfx_draws(self.set, *p)))
        } else {
            gfx_draws(self.set, id)
        };
        self.drawn.insert(id.raw(), drawn);
        drawn
    }

    /// Warn, once for landblock `id`, of its rooms that the world makes or changes (that read
    /// otherwise than the layer under the world, [`Under`], holds them) and whose pool of lights
    /// (those standing in each and in the rooms it sees) holds more than [`LIGHT_POOL`].
    fn lights(&mut self, id: u32, info: &LandblockInfo) {
        let block = id & 0xFFFF_0000;
        let mut rooms: BTreeMap<u32, (dereth_assets::EnvCell, bool)> = BTreeMap::new();
        for k in 0..info.num_cells {
            let cid = DataId(block | (0x0100 + k));
            let Some(bytes) = self.set.cell.read(cid).ok() else {
                continue;
            };
            let changed = self.beneath(cid).as_deref() != Some(&bytes[..]);
            if let Ok(c) = self.set.decode::<dereth_assets::EnvCell>(cid, &bytes) {
                rooms.insert(cid.raw() & 0xFFFF, (c, changed));
            }
        }
        if !rooms.values().any(|(_, changed)| *changed) {
            return;
        }
        let mut own: BTreeMap<u32, usize> = BTreeMap::new();
        for (n, (c, _)) in &rooms {
            let models: Vec<DataId> = c.static_objects.iter().map(|o| o.id).collect();
            let count = models
                .into_iter()
                .filter(|m| self.carries_light(*m))
                .count();
            own.insert(*n, count);
        }
        let crowded: Vec<(u32, usize)> = rooms
            .iter()
            .filter(|(_, (_, changed))| *changed)
            .map(|(n, (c, _))| {
                let pool = own.get(n).copied().unwrap_or(0)
                    + c.visible_cells
                        .iter()
                        .filter(|v| u32::from(**v) != *n)
                        .map(|v| own.get(&u32::from(*v)).copied().unwrap_or(0))
                        .sum::<usize>();
                (*n, pool)
            })
            .filter(|(_, pool)| *pool > LIGHT_POOL)
            .collect();
        let Some(&(worst, most)) = crowded.iter().max_by_key(|(n, pool)| (*pool, u32::MAX - n))
        else {
            return;
        };
        let rooms = match crowded.len() {
            1 => "1 room sees".to_owned(),
            n => format!("{n} rooms see"),
        };
        self.warning(
            id,
            format!(
                "{rooms} more than {LIGHT_POOL} lights (the most, {most}, in {:#010X}): the client \
                 lights each room with the {LIGHT_POOL} nearest",
                block | worst
            ),
        );
    }

    /// Warn of every static that stands inside one of its landblock's buildings and that the
    /// layer under the world ([`Under`], else the files themselves) does not put there: that
    /// layer's statics are not the world's, and the base puts many inside its buildings on purpose
    /// (lights, furniture, a ring of stones in a courtyard). A static whose model draws nothing is not drawn in the walls: a converted
    /// land places the collision of its entrances' shells and their ramps so on purpose.
    fn footprints(&mut self, id: u32, info: &LandblockInfo) {
        if info.buildings.is_empty() || info.objects.is_empty() {
            return;
        }
        let beneath = self
            .under
            .and_then(|u| u.get(&ModernDat::Cell)?.get(&id))
            .map(|st| st.bytes.to_vec())
            .or_else(|| self.set.cell.base().read(DataId(id)).ok());
        let base: Vec<ObjectEntry> = beneath
            .and_then(|b| self.set.decode::<LandblockInfo>(DataId(id), &b).ok())
            .map(|i| i.objects)
            .unwrap_or_default();
        let changed = |o: &ObjectEntry| !base.contains(o);
        if !info.objects.iter().any(changed) {
            return;
        }
        #[allow(clippy::cast_possible_truncation)] // the landblock is the id's top half
        let landblock = (id >> 16) as u16;
        let footprints = Footprints::of(self.set, landblock, info, &mut self.environments);
        for (s, b) in statics_inside(info, &footprints) {
            let o = info.objects[s];
            if !changed(&o) || !self.draws(o.id) {
                continue;
            }
            self.warning(
                id,
                format!(
                    "static {s} ({:#010X} at {:.1}, {:.1}, {:.1}) stands inside building {b} ({:#010X})",
                    o.id.raw(),
                    o.frame.origin.x,
                    o.frame.origin.y,
                    o.frame.origin.z,
                    info.buildings[b].id.raw()
                ),
            );
        }
    }

    fn surface(&mut self, id: u32, bytes: &[u8]) {
        let era = self.set.era;
        let s = match Surface::decode_payload_for(era, DataId(id), bytes) {
            Ok(s) => s,
            Err(e) => return self.problem(id, format!("does not decode: {e}")),
        };
        if s.encode_for(era, DataId(id)).ok().as_deref() != Some(bytes) {
            self.problem(id, "does not encode back to its own bytes");
        }
        if let Some(t) = s.orig_texture_id {
            if !matches!(t.raw() >> 24, 0x05..=0x07) || !self.has_portal(t) {
                self.problem(
                    id,
                    format!(
                        "names texture {:#010X}, which the files do not hold",
                        t.raw()
                    ),
                );
            }
        }
        if let Some(p) = s.orig_palette_id.filter(|p| p.raw() != 0) {
            if !self.has_portal(p) {
                self.problem(
                    id,
                    format!(
                        "names palette {:#010X}, which the files do not hold",
                        p.raw()
                    ),
                );
            }
        }
    }

    fn surface_texture(&mut self, id: u32, bytes: &[u8]) {
        if self.set.layout() == ContainerEra::Classic {
            return self.texture_holding(id, bytes);
        }
        let st = match SurfaceTexture::decode_payload(DataId(id), bytes) {
            Ok(s) => s,
            Err(e) => return self.problem(id, format!("does not decode: {e}")),
        };
        if st.encode() != bytes {
            self.problem(id, "does not encode back to its own bytes");
        }
        for l in &st.source_levels {
            if !matches!(l.raw() >> 24, 0x06 | 0x07) || !self.has_portal(*l) {
                self.problem(
                    id,
                    format!("names image {:#010X}, which the files do not hold", l.raw()),
                );
            }
        }
    }

    /// An image texture of the files whose textures hold their pixels: it reads as the picture
    /// it is, and a paletted one's palette is there.
    fn texture_holding(&mut self, id: u32, bytes: &[u8]) {
        let era = self.set.era;
        let rs = match RenderSurface::from_classic_texture(DataId(id), bytes) {
            Ok(r) => r,
            Err(e) => return self.problem(id, format!("does not decode: {e}")),
        };
        self.picture(id, bytes, &rs, |rs, px| rs.encode_texture_for(era, px));
    }

    fn render_surface(&mut self, id: u32, bytes: &[u8]) {
        let era = self.set.era;
        let rs = match RenderSurface::decode_payload_for(era, DataId(id), bytes) {
            Ok(r) => r,
            Err(e) => return self.problem(id, format!("does not decode: {e}")),
        };
        self.picture(id, bytes, &rs, |rs, px| rs.encode_for(era, px));
    }

    /// A picture's pixels encode back to its record, and its palette is there.
    fn picture(
        &mut self,
        id: u32,
        bytes: &[u8],
        rs: &RenderSurface,
        encode: impl Fn(&RenderSurface, &[u8]) -> Result<Vec<u8>, AssetError>,
    ) {
        match rs.payload(bytes) {
            Some(px) if encode(rs, px).ok().as_deref() == Some(bytes) => {}
            _ => self.problem(id, "does not encode back to its own bytes"),
        }
        if let Some(p) = rs.default_palette_id {
            if !self.has_portal(p) {
                self.problem(
                    id,
                    format!(
                        "names palette {:#010X}, which the files do not hold",
                        p.raw()
                    ),
                );
            }
        }
    }

    /// Cell record `id` as the layer under the world holds it ([`Under`]), else the files
    /// beneath the world's overlay; `None` when neither holds it.
    fn beneath(&self, id: DataId) -> Option<Vec<u8>> {
        self.under
            .and_then(|u| u.get(&ModernDat::Cell)?.get(&id.raw()))
            .map(|st| st.bytes.to_vec())
            .or_else(|| self.set.cell.base().read(id).ok())
    }

    /// An indoor cell: it decodes, and its environment and its piece of that are there. When the
    /// world makes or changes it, each cell its portals lead to and its visible list names is an
    /// indoor cell the files hold, or one the cell beneath the world named already.
    fn env_cell(&mut self, id: u32, bytes: &[u8]) {
        let cell = match self.set.decode::<EnvCell>(DataId(id), bytes) {
            Ok(c) => c,
            Err(e) => {
                return self.problem(id, format!("does not decode as {:?}: {e}", DbType::Cell))
            }
        };
        let env = cell.environment;
        if !self.has_portal(env) {
            self.problem(
                id,
                format!(
                    "names environment {:#010X}, which the files do not hold",
                    env.raw()
                ),
            );
        } else {
            let pieces = self.environments.get(self.set, env).map(|e| e.cells.len());
            match pieces {
                None => self.problem(
                    id,
                    format!(
                        "names environment {:#010X}, which does not decode",
                        env.raw()
                    ),
                ),
                Some(n) if usize::from(cell.cell_struct) >= n => self.problem(
                    id,
                    format!(
                        "is piece {} of environment {:#010X}, which has {n}",
                        cell.cell_struct,
                        env.raw()
                    ),
                ),
                Some(_) => {}
            }
        }
        let beneath = self.beneath(DataId(id));
        if beneath.as_deref() == Some(bytes) {
            return;
        }
        // What the cell beneath named already: no fault of the world's.
        let (led, seen): (BTreeSet<u32>, BTreeSet<u32>) = beneath
            .and_then(|b| self.set.decode::<EnvCell>(DataId(id), &b).ok())
            .map(|c| {
                (
                    portal_cells(&c),
                    c.visible_cells.iter().map(|v| u32::from(*v)).collect(),
                )
            })
            .unwrap_or_default();
        let block = id & 0xFFFF_0000;
        for (p, portal) in cell.portals.iter().enumerate() {
            if portal.other_cell_id == 0xFFFF_FFFF {
                continue;
            }
            let other = portal.other_cell_id & 0xFFFF;
            if led.contains(&other) {
                continue;
            }
            if let Some(why) = self.not_indoor(block, other) {
                self.problem(id, format!("portal {p} leads to cell {other:#06X}, {why}"));
            }
        }
        if let Some((v, why)) = cell
            .visible_cells
            .iter()
            .filter(|v| !seen.contains(&u32::from(**v)))
            .find_map(|v| Some((*v, self.not_indoor(block, u32::from(*v))?)))
        {
            self.problem(id, format!("its visible list names cell {v:#06X}, {why}"));
        }
    }

    /// Why cell `low` of the landblock whose ids start at `block` is no indoor cell; `None` when
    /// it is one the files hold.
    fn not_indoor(&self, block: u32, low: u32) -> Option<&'static str> {
        match low {
            0 => Some("which doesn't exist"),
            1..=0xFF => Some("an outdoor cell's number; indoor cells start at 0x0100"),
            _ if !self.set.cell.contains(DataId(block | low)) => {
                Some("which the files do not hold")
            }
            _ => None,
        }
    }

    /// Any other record: it decodes in its era's layout, when Dereth has a decoder for its kind.
    fn other(&mut self, id: u32, kind: Option<DbType>, bytes: &[u8]) {
        let Some(kind) = kind else { return };
        match decode_any_in(self.set.layout(), kind, DataId(id), bytes) {
            Ok(_) | Err(AssetError::NoDecoder(_)) => {}
            Err(e) => self.problem(id, format!("does not decode as {kind:?}: {e}")),
        }
    }

    fn check(&mut self, t: ModernDat, id: u32) {
        let file = match t {
            ModernDat::Portal | ModernDat::HighRes => self
                .set
                .portal_holder(DataId(id))
                .and_then(|h| self.set.file(h)),
            other => self.set.file(other),
        };
        let Some(bytes) = file.and_then(|f| f.read(DataId(id)).ok()) else {
            // A deleted record: nothing of its own to check.
            return;
        };
        self.report.checked += 1;
        let kind = match t {
            ModernDat::Cell => classify_cell_id(DataId(id)),
            _ => divine_type(DataId(id)),
        };
        if t == ModernDat::Cell && kind.is_none() && DataId(id) != ITERATION_LIST {
            return self.problem(
                id,
                "is numbered as an outdoor cell; indoor cells start at 0x0100",
            );
        }
        match kind {
            Some(DbType::LandBlock) => self.landblock(id, &bytes),
            Some(DbType::Lbi) => self.landblock_info(id, &bytes),
            Some(DbType::Cell) if t == ModernDat::Cell => self.env_cell(id, &bytes),
            Some(DbType::Surface) => self.surface(id, &bytes),
            Some(DbType::SurfaceTexture) => self.surface_texture(id, &bytes),
            Some(DbType::RenderSurface) => self.render_surface(id, &bytes),
            other => self.other(id, other, &bytes),
        }
    }
}

/// Check the records `scope` names in `set` (the files as the world reads them, an overlay over
/// them or not).
#[must_use]
pub fn validate(set: &DatSet, scope: &Scope) -> Report {
    validate_over(set, scope, None)
}

/// [`validate`] of a world built over `under` (its imports' records): what that layer holds as the
/// world reads it is not warned of as the world's own.
#[must_use]
pub fn validate_over(set: &DatSet, scope: &Scope, under: Under<'_>) -> Report {
    let mut report = Report::default();
    for (_, r) in validate_each_over(set, &scope_ids(set, scope), under) {
        report.checked += r.checked;
        report.problems.extend(r.problems);
        report.warnings.extend(r.warnings);
    }
    report
}

/// The records a check of `scope` reads, each by its file and id, in the order it reads them.
#[must_use]
pub fn scope_ids(set: &DatSet, scope: &Scope) -> Vec<(ModernDat, u32)> {
    match scope {
        Scope::All => {
            let portal = [Some(&set.portal), set.highres.as_ref()]
                .into_iter()
                .flatten()
                .flat_map(|f| f.iter_ids().map(DataId::raw).collect::<Vec<_>>())
                .filter(|id| divine_type(DataId(*id)).is_some_and(|k| PORTAL_KINDS.contains(&k)))
                .map(|id| (ModernDat::Portal, id));
            let cell = set
                .cell
                .iter_ids()
                .filter(|id| match classify_cell_id(*id) {
                    Some(k) => matches!(k, DbType::LandBlock | DbType::Lbi | DbType::Cell),
                    None => *id != ITERATION_LIST,
                })
                .map(|id| (ModernDat::Cell, id.raw()));
            portal.chain(cell).collect()
        }
        Scope::Only(ids) => ids
            .iter()
            .flat_map(|(t, ids)| ids.iter().map(move |id| (*t, *id)))
            .collect(),
    }
}

/// The records of [`scope_ids`] that are cell records of the landblocks `landblocks` or portal
/// records of the ids `portal`, found without listing the rest. A record the files don't hold may
/// be named: its check finds nothing ([`validate_each`]). Of every record, a landblock's indoor
/// cells are those its statics record in `set` counts.
#[must_use]
pub fn scope_ids_in(
    set: &DatSet,
    scope: &Scope,
    landblocks: &BTreeSet<u16>,
    portal: &BTreeSet<u32>,
) -> Vec<(ModernDat, u32)> {
    let range = |lb: u16| (u32::from(lb) << 16)..=((u32::from(lb) << 16) | 0xFFFF);
    let counted = |lb: u16| {
        let id = DataId((u32::from(lb) << 16) | 0xFFFE);
        let cells = set
            .cell
            .read(id)
            .ok()
            .and_then(|b| set.decode::<LandblockInfo>(id, &b).ok())
            .map_or(0, |i| i.num_cells);
        (0..cells).map(move |k| (u32::from(lb) << 16) | (0x0100 + k))
    };
    match scope {
        Scope::All => landblocks
            .iter()
            .flat_map(|lb| {
                [0xFFFE, 0xFFFF]
                    .map(|low| (u32::from(*lb) << 16) | low)
                    .into_iter()
                    .chain(counted(*lb))
                    .map(|id| (ModernDat::Cell, id))
            })
            .chain(
                portal
                    .iter()
                    .filter(|id| {
                        divine_type(DataId(**id)).is_some_and(|k| PORTAL_KINDS.contains(&k))
                    })
                    .map(|id| (ModernDat::Portal, *id)),
            )
            .collect(),
        Scope::Only(ids) => ids
            .iter()
            .flat_map(|(t, ids)| {
                let mine: Vec<u32> = match t {
                    ModernDat::Cell => landblocks
                        .iter()
                        .flat_map(|lb| ids.range(range(*lb)).copied())
                        .collect(),
                    _ => ids.intersection(portal).copied().collect(),
                };
                mine.into_iter().map(move |id| (*t, id))
            })
            .collect(),
    }
}

/// Each of the records `ids` checked, in order: what the checks found of each. What one record's
/// checks find depends on it and on the records it names, never on another record's checks.
#[must_use]
pub fn validate_each(set: &DatSet, ids: &[(ModernDat, u32)]) -> Vec<((ModernDat, u32), Report)> {
    validate_each_over(set, ids, None)
}

/// [`validate_each`] of a world built over `under` ([`validate_over`]).
#[must_use]
pub fn validate_each_over(
    set: &DatSet,
    ids: &[(ModernDat, u32)],
    under: Under<'_>,
) -> Vec<((ModernDat, u32), Report)> {
    let mut c = Checker {
        set,
        under,
        report: Report::default(),
        environments: Environments::default(),
        lit: BTreeMap::new(),
        drawn: BTreeMap::new(),
    };
    ids.iter()
        .map(|&(t, id)| {
            c.check(t, id);
            ((t, id), std::mem::take(&mut c.report))
        })
        .collect()
}
