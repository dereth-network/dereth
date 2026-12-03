//! Not ACE: where a world on a converted land sets a player down. Every place the world sends a
//! player (a portal's destination, an emote's teleport) is tried as the server tries a player who
//! arrives there: a person's body placed with the game's own placement, against the land the world
//! is served on (its land, its rooms, and the statics and scenery its files place; not the world's
//! own objects).
//!
//! A destination is a fault when:
//! - **refused:** the placement fails. The server keeps the player where it sent them, inside
//!   whatever refused the body, and a player who logs off there is moved to their lifestone;
//! - **buried:** the body stands, but a floor it could stand on lies over its feet within its
//!   height: the body is inside something (a platform, a step, a building's floor). The floor is
//!   found as a person put down a little higher each time finds it: resting on a walkable surface
//!   straight over where it was asked to stand;
//! - **slid:** the placement puts the body more than [`MOVED`] aside from where it was asked: the
//!   spot is inside something, and the player arrives where the game slid them out of it;
//! - **lifted:** the placement puts the body more than [`MOVED`] straight up: the spot is under the
//!   ground or a floor, and the player arrives on top of it;
//! - **lost:** the room it names is not one the game finds the spot in, from that room or the rooms
//!   it sees: the server puts the player in no room at all.
//!
//! A body set down onto a floor straight below (a destination a little over its floor) stands. One
//! left in the air falls when it arrives: said as a warning, with how far, where a floor is found
//! within [`DEEPEST`] below. One where a person stands against a ledge chest to head high
//! ([`ledge`]) is said as a warning too: at a raised floor's edge a player arriving there can be
//! stuck under it, which a person put down straight over the spot doesn't find, as it slides off
//! the edge.
//!
//! Each fault is said once, with what sends a player there, and with the nearest place a person
//! stands, where one is found ([`suggest`]): straight over the spot, up to [`HIGHEST`] higher, else
//! where the game slides the body. A destination only a portal nothing places leads to is a
//! warning; the rest are errors.
//!
//! The report ([`report`]) lists every destination tried, those where a person stands too: each
//! with every row that sends a player there, its verdict, and for one that isn't a place to stand,
//! what the check says of it and the nearest place a person stands.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};
use empyrean_common::clock::ClockSnapshot;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_content::WorldContent;
use empyrean_entity::enums::{EmoteType, PositionType, PropertyDataId, WeenieType};
use empyrean_world::physics::phys_ext;
use empyrean_world::World;

/// The body put down: a person's (the human male setup).
pub const BODY: u32 = 0x0200_0001;

/// How far the placement may put the body aside or up from where it was asked, in meters, and the
/// destination still be where it says.
pub const MOVED: f32 = 0.5;

/// How far over the body's feet a floor must be to bury it, in meters: less is the rounding of a
/// height written on the floor, or a slope.
pub const OVER: f32 = 0.3;

/// How much higher than a faulty spot a place to stand is looked for, in meters.
pub const HIGHEST: f32 = 4.0;

/// How far under a body left in the air a floor is looked for, in meters.
pub const DEEPEST: f32 = 20.0;

/// How far a body left in the air may be over its floor and not be said to fall, in meters.
pub const FALL: f32 = 1.0;

/// The heights over the destination a person is put down at to find a floor over the body's feet,
/// up to about its height.
const LIFTS: [f32; 7] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75];

/// How far from straight over the destination a person put down higher may rest and the floor it
/// rests on still be over the destination, in meters.
const OVERHEAD: f32 = 0.3;

/// How far out from a place to stand a person is put down to find a ledge beside it, in meters:
/// about the body's reach.
const BESIDE: [f32; 2] = [0.5, 0.75];

/// The eight headings a ledge is looked for along: east, then each an eighth of a turn on.
const HEADINGS: [[f32; 2]; 8] = {
    use std::f32::consts::FRAC_1_SQRT_2 as H;
    [
        [1.0, 0.0],
        [H, H],
        [0.0, 1.0],
        [-H, H],
        [-1.0, 0.0],
        [-H, -H],
        [0.0, -1.0],
        [H, -H],
    ]
};

/// How high over the feet the top of a ledge beside a place to stand may be and a player arriving
/// there be stuck under its edge, in meters: chest to head high. A lower ledge is a step.
const LEDGE: f32 = 1.0;

/// How a row sends a player to a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A portal's destination.
    Portal,
    /// An emote's teleport.
    Teleport,
}

impl Kind {
    /// The report's word for it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Portal => "portal",
            Self::Teleport => "teleport",
        }
    }
}

/// A row that sends a player to a place: how, and the weenie whose row it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Sender {
    pub kind: Kind,
    pub class: u32,
    pub name: String,
    /// Whether anything places it: a portal a placement, a generator or an emote makes; an emote's
    /// teleport always is.
    pub placed: bool,
}

impl Sender {
    /// As the check says it: `portal 2700000 "Portal to Arwic Vault"`, or
    /// `weenie 4 "Guide"'s teleport`.
    #[must_use]
    pub fn text(&self) -> String {
        match self.kind {
            Kind::Portal => format!("portal {} {:?}", self.class, self.name),
            Kind::Teleport => format!("weenie {} {:?}'s teleport", self.class, self.name),
        }
    }
}

/// A place the world sends a player.
#[derive(Clone, Debug, PartialEq)]
pub struct Destination {
    pub position: Position,
    /// Every row that sends a player there, the first found first, once for each time it does.
    pub senders: Vec<Sender>,
}

impl Destination {
    /// Whether anything places what sends a player there.
    #[must_use]
    pub fn placed(&self) -> bool {
        self.senders.iter().any(|s| s.placed)
    }

    /// What the check says sends a player there: the first, and how many more.
    fn sent(&self) -> String {
        let first = self.senders.first().map(Sender::text).unwrap_or_default();
        match self.senders.len().saturating_sub(1) {
            0 => format!("sent by {first}"),
            m => format!("sent by {first} and {m} more"),
        }
    }
}

/// What became of a body put down at a destination.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// It stands where it was asked, or on the floor straight below.
    Stands,
    /// It stands where it was asked, in the air: the floor is this far below, or none is found.
    Floats { by: Option<f32> },
    /// The placement failed.
    Refused,
    /// It stands, with a floor over its feet at this height.
    Buried { floor: f32 },
    /// It stands this far aside from where it was asked, here.
    Slid { by: f32, to: Vec3 },
    /// It stands this far straight over where it was asked.
    Lifted { by: f32 },
    /// It is in no room: the spot isn't in the room it names or one that room sees.
    Lost,
}

impl Verdict {
    /// Whether a player arriving there is put inside something, or somewhere else than it says.
    #[must_use]
    pub fn is_fault(self) -> bool {
        !matches!(self, Self::Stands | Self::Floats { .. })
    }

    /// The report's word for it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Stands => "stood",
            Self::Floats { .. } => "in the air",
            Self::Refused => "refused",
            Self::Buried { .. } => "buried",
            Self::Slid { .. } => "slid",
            Self::Lifted { .. } => "lifted",
            Self::Lost => "no room",
        }
    }
}

/// A destination tried: what became of a body put there, and for one that isn't a place to stand,
/// what the check says of it and the places found to stand instead.
#[derive(Clone, Debug, PartialEq)]
pub struct Tried {
    pub destination: Destination,
    pub verdict: Verdict,
    /// How bad (`error` or `warning`) and the line the check says; none where a person stands.
    pub said: Option<(&'static str, String)>,
    /// The nearest place a person stands ([`suggest`]).
    pub instead: Option<Position>,
    /// For one the game slides the body out of, the place a person stands straight over it
    /// ([`over`]).
    pub over: Option<Position>,
}

/// What the check said: each destination that isn't a place to stand, said as an error or a
/// warning; how many were tried and at how many a person stands; and every destination tried.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub tried: usize,
    pub stands: usize,
    /// Every destination tried, in the order tried.
    pub each: Vec<Tried>,
}

/// The name a weenie gives itself.
fn name_of(w: &empyrean_content::models::world::Weenie) -> String {
    w.weenie_properties_string
        .iter()
        .find(|s| s.r#type == 1)
        .map_or_else(String::new, |s| s.value.clone())
}

fn position(cell: u32, at: Vec3, rotation: Quat) -> Position {
    Position::new(CellId(cell), Frame::new(at, rotation))
}

/// Every place `c` sends a player, each once: the destination of each portal (by the first that
/// leads there, and how many more do), and each emote's teleport.
#[must_use]
pub fn destinations(c: &WorldContent) -> Vec<Destination> {
    let placed: BTreeSet<u32> = c
        .landblock_instances
        .iter()
        .map(|i| i.weenie_class_id)
        .chain(c.weenies.iter().flat_map(|w| {
            w.weenie_properties_generator
                .iter()
                .map(|g| g.weenie_class_id)
        }))
        .chain(c.weenies.iter().flat_map(|w| {
            w.weenie_properties_did
                .iter()
                .filter(|d| {
                    d.r#type == PropertyDataId::LinkedPortalOne.0
                        || d.r#type == PropertyDataId::LinkedPortalTwo.0
                })
                .map(|d| d.value)
        }))
        .collect();
    // Keyed by the place, to the bit: the same place said once.
    let mut by: BTreeMap<(u32, [u32; 3]), Destination> = BTreeMap::new();
    let mut add = |pos: Position, sender: Sender| {
        let o = pos.frame.origin;
        let key = (pos.cell.0, [o.x.to_bits(), o.y.to_bits(), o.z.to_bits()]);
        by.entry(key)
            .or_insert(Destination {
                position: pos,
                senders: Vec::new(),
            })
            .senders
            .push(sender);
    };
    let teleports = [EmoteType::TeleportTarget.0, EmoteType::TeleportSelf.0];
    for w in &c.weenies {
        let portal = u32::try_from(w.r#type).is_ok_and(|t| t == WeenieType::Portal.0);
        if portal {
            for p in &w.weenie_properties_position {
                if p.position_type != PositionType::Destination.0 || p.obj_cell_id == 0 {
                    continue;
                }
                add(
                    position(
                        p.obj_cell_id,
                        Vec3::new(p.origin_x, p.origin_y, p.origin_z),
                        Quat::new(p.angles_w, p.angles_x, p.angles_y, p.angles_z),
                    ),
                    Sender {
                        kind: Kind::Portal,
                        class: w.class_id,
                        name: name_of(w),
                        placed: placed.contains(&w.class_id),
                    },
                );
            }
        }
        for e in &w.weenie_properties_emote {
            for a in &e.weenie_properties_emote_action {
                let teleport = i32::try_from(a.r#type).is_ok_and(|t| teleports.contains(&t));
                let (true, Some(cell), Some(x), Some(y), Some(z)) =
                    (teleport, a.obj_cell_id, a.origin_x, a.origin_y, a.origin_z)
                else {
                    continue;
                };
                if cell == 0 {
                    continue;
                }
                let q = Quat::new(
                    a.angles_w.unwrap_or(1.0),
                    a.angles_x.unwrap_or(0.0),
                    a.angles_y.unwrap_or(0.0),
                    a.angles_z.unwrap_or(0.0),
                );
                add(
                    position(cell, Vec3::new(x, y, z), q),
                    Sender {
                        kind: Kind::Teleport,
                        class: w.class_id,
                        name: name_of(w),
                        placed: true,
                    },
                );
            }
        }
    }
    by.into_values().collect()
}

/// The server's world over the AC1 files in `dats`, with the land's overlay in `land` over them
/// where one is given.
///
/// # Errors
/// Files that don't open, or an overlay that isn't over them.
pub fn world_on(dats: &Path, land: Option<&Path>) -> Result<World, String> {
    let mut real = empyrean_dat::RealDats::open_era(dats, dereth_primitives::ContainerEra::Modern)
        .map_err(|e| format!("{}: {e}", dats.display()))?;
    if let Some(land) = land {
        real = real.with_overlay(land)?;
    }
    let manager = empyrean_dat::DatManager::initialize(Arc::new(real))
        .map_err(|e| format!("{}: {e:?}", dats.display()))?;
    Ok(world_of(manager))
}

/// The server's world over `dats`, at the start of its calendar.
#[must_use]
pub fn world_of(dats: Arc<empyrean_dat::DatManager>) -> World {
    World::new(
        ClockSnapshot {
            portal_year_ticks: 0.0,
            unix_time: 0.0,
            utc: DotNetDateTime::new(2026, 1, 1),
            monotonic: Duration::ZERO,
        },
        dats,
    )
}

/// The landblocks a body at `cell` may meet: its own, and for one on the land the eight round it.
#[must_use]
pub fn blocks_round(cell: u32) -> Vec<u16> {
    #[allow(clippy::cast_possible_truncation)] // the landblock is the cell's high sixteen bits
    let lb = (cell >> 16) as u16;
    if cell & 0xFFFF >= 0x0100 {
        return vec![lb];
    }
    let (x, y) = (i32::from(lb >> 8), i32::from(lb & 0xFF));
    let mut out = Vec::with_capacity(9);
    for dx in -1..=1 {
        for dy in -1..=1 {
            let (bx, by) = (x + dx, y + dy);
            if (0..=0xFE).contains(&bx) && (0..=0xFE).contains(&by) {
                #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                out.push(((bx as u16) << 8) | by as u16);
            }
        }
    }
    out
}

/// `at` in the frame of `pos`'s landblock: a position across a landblock's edge is the same place
/// in another block's frame.
fn in_frame_of(pos: &Position, at: &Position) -> Vec3 {
    let o = at.frame.origin;
    if at.cell.0 >> 16 == pos.cell.0 >> 16 {
        return o;
    }
    let (ax, ay) = (pos.cell.0 >> 24, (pos.cell.0 >> 16) & 0xFF);
    let (bx, by) = (at.cell.0 >> 24, (at.cell.0 >> 16) & 0xFF);
    #[allow(clippy::cast_precision_loss)]
    Vec3::new(
        o.x + (bx as f32 - ax as f32) * 192.0,
        o.y + (by as f32 - ay as f32) * 192.0,
        o.z,
    )
}

/// How far apart two points are across the ground, `dx` and `dy` apart.
fn across(dx: f32, dy: f32) -> f32 {
    (dx * dx + dy * dy).sqrt()
}

/// Where a person put down at `pos` is in `w` (its landblocks loaded).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Placed {
    /// It stands here, resting on a floor or not.
    At(Position, bool),
    /// The placement found no room for it.
    Lost,
    /// The placement failed.
    Refused,
}

/// Where a person put down at `pos` is in `w`. The body is taken out of the world again.
fn place(w: &mut World, pos: &Position, guid: u32) -> Placed {
    let body = phys_ext::make_object(w, BODY, guid, true);
    let placed = if phys_ext::enter_world(w, body, pos) {
        match w.physics.get(body) {
            Some(o) if o.cell.is_some() => Placed::At(o.position, o.transient_state.on_walkable()),
            _ => Placed::Lost,
        }
    } else {
        Placed::Refused
    };
    phys_ext::destroy_object(w, body);
    placed
}

/// Where a person put down at `pos` stands, as a destination: `pos` at the place it stands.
fn standing_at(w: &mut World, pos: &Position, guid: u32) -> Option<Position> {
    let Placed::At(at, _) = place(w, pos, guid) else {
        return None;
    };
    let mut s = *pos;
    s.cell = at.cell;
    s.frame.origin = at.frame.origin;
    Some(s)
}

/// Where a person put down at `pos` without entering the world would rest on a walkable floor,
/// in `pos`'s landblock's frame; `None` where the placement fails or leaves it in the air.
fn rests(w: &mut World, probe: dereth_physics::PhysHandle, pos: &Position) -> Option<Vec3> {
    let t = w.physics.placement_transition(probe, pos)?;
    let rested = t.collision_info.contact_plane_valid
        && t.collision_info.contact_plane.normal.z >= dereth_physics::globals::FLOOR_Z;
    rested.then(|| in_frame_of(pos, &t.sphere_path.curr_pos))
}

/// For a place a person stands, how high over its feet the top of a ledge beside it is, where one
/// is chest to head high ([`LEDGE`] up to the highest of [`LIFTS`]): a person put down that high
/// [`BESIDE`] it, in each of eight directions, rests on it (let down onto it from where it was put
/// down, if left in the air). Such a place stands, but at a raised floor's edge a player arriving
/// there can be stuck under it, which a body put down straight over the place doesn't find: it
/// slides off the edge. `guid` keys the body it makes, which it takes out of the world again.
pub fn ledge(w: &mut World, pos: &Position, guid: u32) -> Option<f32> {
    let Placed::At(at, _) = place(w, pos, guid) else {
        return None;
    };
    let feet = in_frame_of(pos, &at).z;
    let top = LIFTS[LIFTS.len() - 1];
    let probe = phys_ext::make_object(w, BODY, guid.wrapping_add(1), true);
    let mut found = None;
    'out: for r in BESIDE {
        for [dx, dy] in HEADINGS {
            for lift in LIFTS.into_iter().filter(|l| *l >= LEDGE) {
                let mut down = *pos;
                down.frame.origin.x += r * dx;
                down.frame.origin.y += r * dy;
                down.frame.origin.z += lift;
                let mut rest = rests(w, probe, &down);
                while rest.is_none() && down.frame.origin.z > feet + LEDGE {
                    down.frame.origin.z -= 0.05;
                    rest = rests(w, probe, &down);
                }
                if let Some(rest) = rest {
                    let rise = rest.z - feet;
                    if (LEDGE..=top).contains(&rise) {
                        found = Some(rise);
                        break 'out;
                    }
                }
            }
        }
    }
    phys_ext::destroy_object(w, probe);
    found
}

/// What becomes of a person put down at `pos` in `w`, its landblocks loaded. `guid` keys the
/// bodies it makes, which it takes out of the world again.
pub fn verdict(w: &mut World, pos: &Position, guid: u32) -> Verdict {
    let (at, walkable) = match place(w, pos, guid) {
        Placed::At(at, walkable) => (at, walkable),
        Placed::Lost => return Verdict::Lost,
        Placed::Refused => return Verdict::Refused,
    };
    let asked = pos.frame.origin;
    let got = in_frame_of(pos, &at);
    let aside = across(got.x - asked.x, got.y - asked.y);
    if aside > MOVED {
        return Verdict::Slid {
            by: (aside * aside + (got.z - asked.z).powi(2)).sqrt(),
            to: got,
        };
    }
    if got.z - asked.z > MOVED {
        return Verdict::Lifted {
            by: got.z - asked.z,
        };
    }
    let probe = phys_ext::make_object(w, BODY, guid.wrapping_add(1), true);
    // A person put down higher each time, straight over the destination: the first to rest on a
    // floor over the body's feet finds it.
    let mut floor = None;
    for lift in LIFTS {
        let mut up = *pos;
        up.frame.origin.z += lift;
        if let Some(rest) = rests(w, probe, &up) {
            let side = across(rest.x - asked.x, rest.y - asked.y);
            if side <= OVERHEAD && rest.z > got.z + OVER {
                floor = Some(rest.z);
                break;
            }
        }
    }
    // A body left in the air: the floor under it, put down lower each time (a tenth of a meter
    // at a time for the first meter, then half a meter); a floor sloped away from under it counts,
    // as the body falls onto it and slides.
    let mut under = None;
    if floor.is_none() && !walkable {
        let mut d = 0.1;
        while d <= DEEPEST {
            let mut down = *pos;
            down.frame.origin.z -= d;
            if let Some(rest) = rests(w, probe, &down) {
                if rest.z < got.z {
                    under = Some(got.z - rest.z);
                    break;
                }
            }
            d += if d < 1.0 { 0.1 } else { 0.5 };
        }
    }
    phys_ext::destroy_object(w, probe);
    match (floor, walkable) {
        (Some(floor), _) => Verdict::Buried { floor },
        (None, true) => Verdict::Stands,
        (None, false) => match under {
            Some(by) if by <= FALL => Verdict::Stands,
            by => Verdict::Floats { by },
        },
    }
}

/// The nearest place a person stands for a destination whose verdict is `v`: for one the game
/// slides out of something, straight over it where that is within [`MOVED`] of it (a spot a hair
/// into its floor), else where the game slides the body; for one it lifts, where it lifts it (where
/// a player arriving there stands now); for one in the air, on the floor under it; for one in no
/// room, the room of its landblock the spot is in; else straight over it, up to [`HIGHEST`] higher.
/// `None` where none is found.
pub fn suggest(w: &mut World, pos: &Position, v: Verdict, guid: u32) -> Option<Position> {
    let stands =
        |w: &mut World, s: Option<Position>| s.filter(|s| verdict(w, s, guid) == Verdict::Stands);
    if let Verdict::Slid { .. } = v {
        let up = over(w, pos, guid);
        if up.is_some_and(|u| u.cell == pos.cell && u.frame.origin.z - pos.frame.origin.z <= MOVED)
        {
            return up;
        }
    }
    match v {
        Verdict::Slid { .. } | Verdict::Lifted { .. } => {
            let s = standing_at(w, pos, guid);
            if let Some(s) = stands(w, s) {
                return Some(s);
            }
        }
        Verdict::Floats { by: Some(by) } => {
            let mut down = *pos;
            down.frame.origin.z -= by;
            let s = standing_at(w, &down, guid);
            return stands(w, s);
        }
        Verdict::Lost => return found_room(w, pos, guid),
        _ => {}
    }
    over(w, pos, guid)
}

/// The place a person stands straight over `pos`: the lowest of up to [`HIGHEST`] higher at which
/// a person put down stands, where it is set down.
pub fn over(w: &mut World, pos: &Position, guid: u32) -> Option<Position> {
    let mut lift = 0.1;
    while lift <= HIGHEST + 1e-3 {
        let mut up = *pos;
        up.frame.origin.z += lift;
        if verdict(w, &up, guid) == Verdict::Stands {
            return standing_at(w, &up, guid);
        }
        lift += 0.1;
    }
    None
}

/// For a destination in no room the game finds: the spot in the first room of its landblock the
/// game finds it in, where a person stands.
fn found_room(w: &mut World, pos: &Position, guid: u32) -> Option<Position> {
    let block = pos.cell.0 & 0xFFFF_0000;
    let rooms = w
        .dats
        .cell_dat()
        .read_from_dat::<empyrean_dat::file_types::LandblockInfo>(block | 0xFFFE)
        .map_or(0, |i| i.num_cells);
    for i in 0..rooms {
        let mut s = *pos;
        s.cell = CellId(block | (0x100 + i));
        let found = w
            .physics
            .adjust_position(&s, Vec3::new(0.0, 0.0, 0.5))
            .and_then(|(_, c)| c);
        if found != Some(s.cell) {
            continue;
        }
        if verdict(w, &s, guid) == Verdict::Stands {
            return standing_at(w, &s, guid);
        }
    }
    None
}

/// `pos` as the check says a place: its cell and point, its height to the tenth of a millimeter
/// (a floor's height is written to the millimeter, and a body rests 5 mm over it).
#[must_use]
pub fn place_text(pos: &Position) -> String {
    let o = pos.frame.origin;
    format!("{:#010X} [{:.3} {:.3} {:.4}]", pos.cell.0, o.x, o.y, o.z)
}

/// Every destination of `c` tried on the land in `land` over the AC1 files in `dats` (on the AC1
/// files alone where no land is given), a landblock's at a time.
///
/// # Errors
/// Files that don't open, or an overlay that isn't over them.
pub fn check(c: &WorldContent, dats: &Path, land: Option<&Path>) -> Result<Said, String> {
    let mut w = world_on(dats, land)?;
    Ok(check_in(&mut w, c))
}

/// Every destination of `c` tried in `w`, a landblock's at a time: the landblocks a body there may
/// meet are loaded, and those no longer needed let go.
pub fn check_in(w: &mut World, c: &WorldContent) -> Said {
    let mut all = destinations(c);
    all.sort_by_key(|d| (d.position.cell.0 >> 16, d.position.cell.0));
    let mut out = Said::default();
    let mut loaded: BTreeSet<u16> = BTreeSet::new();
    let mut guid = 0x7F00_0000u32;
    for d in all {
        let want: BTreeSet<u16> = blocks_round(d.position.cell.0).into_iter().collect();
        for lb in loaded.difference(&want).copied().collect::<Vec<_>>() {
            phys_ext::unload_landblock(w, lb);
            loaded.remove(&lb);
        }
        for &lb in &want {
            if loaded.insert(lb) {
                phys_ext::load_landblock(w, lb);
            }
        }
        guid = guid.wrapping_add(2);
        let v = verdict(w, &d.position, guid);
        out.tried += 1;
        let place = place_text(&d.position);
        let sent = d.sent();
        if v == Verdict::Stands {
            out.stands += 1;
            let said = ledge(w, &d.position, guid).map(|rise| {
                let line = format!(
                    "{place}: a person stands against a ledge chest-to-head high, its top {rise:.2} m over the feet: a player arriving may be stuck under its edge ({sent})"
                );
                out.warnings.push(line.clone());
                ("warning", line)
            });
            out.each.push(Tried {
                destination: d,
                verdict: v,
                said,
                instead: None,
                over: None,
            });
            continue;
        }
        if !v.is_fault() {
            if let Verdict::Floats { by } = v {
                let how = by.map_or_else(
                    || format!("no floor within {DEEPEST:.0} m"),
                    |b| format!("its floor {b:.2} m below"),
                );
                let instead = suggest(w, &d.position, v, guid);
                let fix = instead
                    .as_ref()
                    .map(|s| format!("; a person stands at {}", place_text(s)))
                    .unwrap_or_default();
                let line = format!(
                    "{place}: a person put there is in the air, {how}, and falls ({sent}){fix}"
                );
                out.warnings.push(line.clone());
                out.each.push(Tried {
                    destination: d,
                    verdict: v,
                    said: Some(("warning", line)),
                    instead,
                    over: None,
                });
            }
            continue;
        }
        let instead = suggest(w, &d.position, v, guid);
        // Refused by a hair: the spot is on its floor, the body's lowest sphere just into it.
        let hair = instead.as_ref().is_some_and(|s| {
            s.cell == d.position.cell && (s.frame.origin.z - d.position.frame.origin.z).abs() < 0.05
        });
        let what = match v {
            Verdict::Refused if hair => {
                "a person can't be placed there, its feet a hair into the floor: the player stands, but a relog there is refused and moved to their lifestone"
                    .to_owned()
            }
            Verdict::Refused => {
                "a person can't be placed there: the player is left inside what refuses the body"
                    .to_owned()
            }
            Verdict::Buried { floor } => format!(
                "a person stands with a floor {:.2} m over its feet: buried in it",
                floor - d.position.frame.origin.z
            ),
            Verdict::Slid { by, to } => format!(
                "a person is slid {by:.2} m out of something, to [{:.3} {:.3} {:.3}]",
                to.x, to.y, to.z
            ),
            Verdict::Lifted { by } => {
                format!("a person is lifted {by:.2} m: the spot is under the ground or a floor")
            }
            Verdict::Lost => {
                "the spot isn't in the room it names or one that room sees: the server puts the player in no room"
                    .to_owned()
            }
            Verdict::Stands | Verdict::Floats { .. } => unreachable!("not a fault"),
        };
        let fix = instead.as_ref().map_or_else(
            || "; no place to stand found over it".to_owned(),
            |s| format!("; a person stands at {}", place_text(s)),
        );
        // One the game slides out of something may have a top to stand on, straight over it.
        let above = match v {
            Verdict::Slid { .. } => over(w, &d.position, guid),
            _ => None,
        };
        let fix = match &above {
            Some(a) => format!("{fix}, or over it at {}", place_text(a)),
            None => fix,
        };
        let line = format!("{place}: {what} ({sent}){fix}");
        let said = if d.placed() {
            out.errors.push(line.clone());
            ("error", line)
        } else {
            let line = format!("{line}; nothing places what sends a player there");
            out.warnings.push(line.clone());
            ("warning", line)
        };
        out.each.push(Tried {
            destination: d,
            verdict: v,
            said: Some(said),
            instead,
            over: above,
        });
    }
    out
}

/// Where a row is written: the layer whose row set it (`base`, or a patch's id), and the pack and
/// the place in its files; a row a snapshot brings (the base's own, a checkpoint's) has no pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub layer: String,
    pub pack: Option<String>,
    pub at: Option<dereth_pack::Loc>,
}

/// An `f32` as a number of JSON, written as its shortest decimal: a point reads as its row writes
/// it.
fn num(x: f32) -> serde_json::Value {
    x.to_string()
        .parse::<f64>()
        .ok()
        .and_then(serde_json::Number::from_f64)
        .map_or(serde_json::Value::Null, serde_json::Value::Number)
}

fn point(p: Vec3) -> serde_json::Value {
    serde_json::json!([num(p.x), num(p.y), num(p.z)])
}

/// A place as the report writes it: its cell, as the check says it, and its point.
fn place_json(pos: &Position) -> serde_json::Value {
    serde_json::json!({
        "cell": format!("{:#010X}", pos.cell.0),
        "at": point(pos.frame.origin),
    })
}

/// Every destination tried, as `world check --report` writes it: `tried`, `stands`, `errors` and
/// `warnings` (as the check counts them), and `destinations`, in the order tried, each with:
/// - `cell` and `at`: the place;
/// - `verdict`: `stood`, `in the air`, `refused`, `buried`, `slid`, `lifted` or `no room`, and `by`
///   how far, in meters: slid out of something, lifted, the floor over a buried body's feet, or the
///   floor under one in the air (`null`: none within [`DEEPEST`]); `to`, where one slid stands;
/// - `rows`: every row that sends a player there, each its `kind` (`portal` or `teleport`), the
///   weenie's `class` and `name`, whether anything places it (`placed`), and where it is written
///   (`layer`, `pack`, `file` and `line`; a snapshot's row, its `layer` alone) when `written`
///   knows;
/// - for one that isn't a place to stand: `severity` (`error` or `warning`), `text` as the check
///   says it, `stands_at`, the nearest place a person stands (`null`: none found), and for one
///   slid, `over`, the place straight over it where a person stands, when found.
#[must_use]
pub fn report(s: &Said, written: &dyn Fn(&Sender) -> Option<Written>) -> serde_json::Value {
    let destinations: Vec<serde_json::Value> = s
        .each
        .iter()
        .map(|t| {
            let pos = &t.destination.position;
            let rows: Vec<serde_json::Value> = t
                .destination
                .senders
                .iter()
                .map(|r| {
                    let mut o = serde_json::json!({
                        "kind": r.kind.word(),
                        "class": r.class,
                        "name": r.name,
                        "placed": r.placed,
                    });
                    if let Some(w) = written(r) {
                        o["layer"] = w.layer.into();
                        if let Some(pack) = w.pack {
                            o["pack"] = pack.into();
                        }
                        if let Some(at) = w.at {
                            o["file"] = at.file.display().to_string().into();
                            o["line"] = at.line.into();
                        }
                    }
                    o
                })
                .collect();
            let mut d = place_json(pos);
            d["verdict"] = t.verdict.word().into();
            match t.verdict {
                Verdict::Floats { by } => d["by"] = by.map_or(serde_json::Value::Null, num),
                Verdict::Buried { floor } => d["by"] = num(floor - pos.frame.origin.z),
                Verdict::Lifted { by } => d["by"] = num(by),
                Verdict::Slid { by, to } => {
                    d["by"] = num(by);
                    d["to"] = point(to);
                }
                Verdict::Stands | Verdict::Refused | Verdict::Lost => {}
            }
            d["rows"] = rows.into();
            if let Some((severity, text)) = &t.said {
                d["severity"] = (*severity).into();
                d["text"] = text.clone().into();
                d["stands_at"] = t
                    .instead
                    .as_ref()
                    .map_or(serde_json::Value::Null, place_json);
            }
            if let Some(o) = &t.over {
                d["over"] = place_json(o);
            }
            d
        })
        .collect();
    serde_json::json!({
        "tried": s.tried,
        "stands": s.stands,
        "errors": s.errors.len(),
        "warnings": s.warnings.len(),
        "destinations": destinations,
    })
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: where a world on a converted land sets a player down)
    //! Fixture: small worlds made here; with `real-content`, the retail dats.
    use super::*;
    use empyrean_content::models::world::{
        LandblockInstance, Weenie, WeeniePropertiesEmote, WeeniePropertiesEmoteAction,
        WeeniePropertiesPosition,
    };

    fn portal(class: u32, cell: u32, at: [f32; 3]) -> Weenie {
        Weenie {
            class_id: class,
            r#type: i32::try_from(WeenieType::Portal.0).expect("a type"),
            weenie_properties_position: vec![WeeniePropertiesPosition {
                position_type: PositionType::Destination.0,
                obj_cell_id: cell,
                origin_x: at[0],
                origin_y: at[1],
                origin_z: at[2],
                angles_w: 1.0,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// Each place a portal or an emote's teleport sends a player is listed once, with the first
    /// thing that sends a player there and how many more do, and whether anything places it.
    #[test]
    fn each_place_a_player_is_sent_is_listed_once_with_what_sends_them() {
        let mut c = WorldContent::default();
        c.weenies.push(portal(1, 0xA9B4_0001, [10.0, 10.0, 50.0]));
        c.weenies.push(portal(2, 0xA9B4_0001, [10.0, 10.0, 50.0]));
        c.weenies.push(portal(3, 0x0007_0100, [1.0, 2.0, 3.0]));
        let mut asker = Weenie {
            class_id: 4,
            ..Default::default()
        };
        asker.weenie_properties_emote = vec![WeeniePropertiesEmote {
            weenie_properties_emote_action: vec![WeeniePropertiesEmoteAction {
                r#type: u32::try_from(EmoteType::TeleportTarget.0).expect("a type"),
                obj_cell_id: Some(0x0007_0101),
                origin_x: Some(4.0),
                origin_y: Some(5.0),
                origin_z: Some(6.0),
                ..Default::default()
            }],
            ..Default::default()
        }];
        c.weenies.push(asker);
        c.landblock_instances.push(LandblockInstance {
            weenie_class_id: 2,
            obj_cell_id: 0xA9B4_0002,
            ..Default::default()
        });
        let d = destinations(&c);
        assert_eq!(d.len(), 3, "{d:?}");
        let at = |cell: u32| {
            d.iter()
                .find(|d| d.position.cell.0 == cell)
                .expect("listed")
        };
        let shared = at(0xA9B4_0001);
        assert_eq!(shared.sent(), "sent by portal 1 \"\" and 1 more");
        let classes: Vec<(Kind, u32, bool)> = shared
            .senders
            .iter()
            .map(|s| (s.kind, s.class, s.placed))
            .collect();
        assert_eq!(classes, [(Kind::Portal, 1, false), (Kind::Portal, 2, true)]);
        assert!(shared.placed(), "portal 2 is placed, and leads there too");
        assert!(!at(0x0007_0100).placed(), "nothing places portal 3");
        let t = at(0x0007_0101);
        assert!(t.placed() && t.sent().contains("teleport"), "{t:?}");
        assert_eq!((t.senders[0].kind, t.senders[0].class), (Kind::Teleport, 4));
        assert_eq!(t.position.frame.origin, Vec3::new(4.0, 5.0, 6.0));
    }

    #[cfg(feature = "real-content")]
    mod real_content {
        //! Fixture: the retail dats.
        use super::super::*;

        fn world_with(block: u16) -> World {
            let mut w = world_on(&dereth_dat::testing::dat_dir(), None).expect("the retail dats");
            for lb in blocks_round(u32::from(block) << 16 | 1) {
                phys_ext::load_landblock(&mut w, lb);
            }
            w
        }

        fn at(cell: u32, x: f32, y: f32, z: f32) -> Position {
            Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
        }

        /// The open land west of Holtburg: a person put on the ground stands; one put a meter
        /// under it is lifted onto it; one put six meters over it is in the air, its floor six
        /// meters below, and the place to stand is the ground.
        #[test]
        fn on_open_land_a_person_stands_on_the_ground_is_lifted_from_under_it_and_floats_over_it() {
            let mut w = world_with(0xA8B4);
            let probe = at(0xA8B4_0025, 100.0, 100.0, 0.0);
            let ground = w.physics.terrain_height_at(&probe).expect("land");
            let on = at(0xA8B4_0025, 100.0, 100.0, ground);
            assert_eq!(verdict(&mut w, &on, 0x7F00_0010), Verdict::Stands);
            let under = at(0xA8B4_0025, 100.0, 100.0, ground - 1.0);
            match verdict(&mut w, &under, 0x7F00_0010) {
                Verdict::Lifted { by } => assert!((by - 1.0).abs() < 0.05, "{by}"),
                v => panic!("{v:?}"),
            }
            let over = at(0xA8B4_0025, 100.0, 100.0, ground + 6.0);
            let v = verdict(&mut w, &over, 0x7F00_0010);
            match v {
                Verdict::Floats { by: Some(by) } => assert!((by - 6.0).abs() < 0.3, "{by}"),
                v => panic!("{v:?}"),
            }
            let s = suggest(&mut w, &over, v, 0x7F00_0010).expect("the ground");
            assert!(
                (s.frame.origin.z - ground).abs() < 0.05,
                "{s:?} over {ground}"
            );
        }

        /// The hive of Holtburg's Training Academy: a person put with its feet on the floor, its
        /// lowest sphere 5 mm in it, is refused; the place to stand is a hair over it.
        #[test]
        fn a_person_put_a_hair_into_a_rooms_floor_is_refused_and_stands_a_hair_over_it() {
            let mut w = world_with(0x8602);
            let floor = at(0x8602_010E, 178.25, -246.75, -12.0);
            let v = verdict(&mut w, &floor, 0x7F00_0010);
            assert_eq!(v, Verdict::Refused);
            let s = suggest(&mut w, &floor, v, 0x7F00_0010).expect("a place to stand");
            let lift = s.frame.origin.z + 12.0;
            assert!(lift > 0.0 && lift < 0.05, "{s:?}");
            assert_eq!(verdict(&mut w, &s, 0x7F00_0010), Verdict::Stands);
        }

        /// Caul's Oasis portal sets a person at the foot of a ledge whose top is 1.2 m over its
        /// feet: it stands there, and the check says so as a warning; on the open land west of
        /// Holtburg there is no ledge.
        #[test]
        fn a_person_beside_a_ledge_chest_to_head_high_stands_and_is_warned_of() {
            let mut w = world_with(0x0D07);
            let oasis = at(0x0D07_0014, 63.685, 84.12, 52.314);
            assert_eq!(verdict(&mut w, &oasis, 0x7F00_0010), Verdict::Stands);
            let rise = ledge(&mut w, &oasis, 0x7F00_0010).expect("a ledge");
            assert!((rise - 1.2).abs() < 0.05, "{rise}");
            let mut w = world_with(0xA8B4);
            let probe = at(0xA8B4_0025, 100.0, 100.0, 0.0);
            let ground = w.physics.terrain_height_at(&probe).expect("land");
            let open = at(0xA8B4_0025, 100.0, 100.0, ground);
            assert_eq!(ledge(&mut w, &open, 0x7F00_0010), None);
            let mut c = WorldContent::default();
            c.weenies
                .push(super::portal(1, 0x0D07_0014, [63.685, 84.12, 52.314]));
            let s = check(&c, &dereth_dat::testing::dat_dir(), None).expect("checked");
            assert_eq!((s.tried, s.stands, s.errors.len()), (1, 1, 0));
            assert_eq!(
                s.warnings,
                ["0x0D070014 [63.685 84.120 52.3140]: a person stands against a ledge chest-to-head high, its top 1.20 m over the feet: a player arriving may be stuck under its edge (sent by portal 1 \"\")"],
            );
        }

        /// A small world whose portals lead to those places, checked on the retail files: its
        /// report lists every one, the one where a person stands too, each with its verdict.
        #[test]
        fn a_small_worlds_report_on_the_retail_files_lists_each_place_with_its_verdict() {
            let ground = world_with(0xA8B4)
                .physics
                .terrain_height_at(&at(0xA8B4_0025, 100.0, 100.0, 0.0))
                .expect("land");
            let mut c = WorldContent::default();
            for (class, z) in [(1, ground), (2, ground - 1.0), (3, ground + 6.0)] {
                c.weenies
                    .push(super::portal(class, 0xA8B4_0025, [100.0, 100.0, z]));
            }
            c.weenies
                .push(super::portal(4, 0x8602_010E, [178.25, -246.75, -12.0]));
            let s = check(&c, &dereth_dat::testing::dat_dir(), None).expect("checked");
            let text = report(&s, &|_| None).to_string();
            let r: serde_json::Value = serde_json::from_str(&text).expect("JSON");
            let verdicts: BTreeMap<u64, &str> = r["destinations"]
                .as_array()
                .expect("destinations")
                .iter()
                .map(|d| {
                    (
                        d["rows"][0]["class"].as_u64().expect("a class"),
                        d["verdict"].as_str().expect("a verdict"),
                    )
                })
                .collect();
            assert_eq!(
                verdicts,
                BTreeMap::from([
                    (1, "stood"),
                    (2, "lifted"),
                    (3, "in the air"),
                    (4, "refused")
                ]),
                "{text}"
            );
            let refused = &r["destinations"]
                .as_array()
                .expect("destinations")
                .iter()
                .find(|d| d["verdict"] == "refused")
                .expect("refused");
            assert_eq!(refused["severity"], "warning", "nothing places portal 4");
            let z = refused["stands_at"]["at"][2]
                .as_f64()
                .expect("a place to stand");
            assert!(z > -12.0 && z < -11.95, "a hair over the floor: {text}");
        }
    }
}
