//! Places as plugins name them, and the arithmetic between them.
//!
//! A plugin names a place one of two ways:
//!
//! - by **map coordinates**, `{ ns = 42.2, ew = 33.8 }` (south and west negative), the numbers the
//!   radar shows and players trade; these name a place outdoors;
//! - by **cell and offset**, `{ cell = 0x01D90108, x = 10, y = 20, z = 0 }`, which names any place,
//!   indoors or out.
//!
//! A list of places may be given packed, as parallel lists of numbers ([`Points`]).
//!
//! Positions the host reports carry both (map coordinates only outdoors), and a heading in degrees
//! clockwise from north.
//!
//! One map unit is 240 metres (ten 24-metre cells), and the map's origin sits 101.9 units west and
//! south of the corner of the world, so a cell whose corner is at landscape cell `(lx, ly)` shows as
//! `(ly − 1024) × 0.1 + 0.5` north and `(lx − 1024) × 0.1 + 0.5` east, as the radar shows it.

use dereth_plugin_api::{CallError, Value};
use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};

/// Metres along one side of a landblock.
pub const BLOCK: f64 = 192.0;
/// Metres per map unit.
pub const UNIT: f64 = 240.0;
/// Map units from the world's corner to the map's origin.
pub const ORIGIN: f64 = 101.9;

/// How far above the ground each end of a line of sight runs, metres: about a body's middle.
pub const SIGHT_HEIGHT: f64 = 1.0;

/// `p` raised `h` metres.
#[must_use]
pub fn raised(p: &Position, h: f64) -> Position {
    let mut out = *p;
    #[allow(clippy::cast_possible_truncation)]
    {
        out.frame.origin.z += h as f32;
    }
    out
}

/// Whether a cell is outdoors (a landscape cell rather than a dungeon or building cell).
#[must_use]
pub fn outdoors(cell: CellId) -> bool {
    (cell.0 & 0xFFFF) < 0x100
}

/// The position's place in metres from the world's corner: its landblock's corner plus its offset.
/// Inside one landblock this is exact for every cell; across landblocks it is exact outdoors.
#[must_use]
pub fn global(p: &Position) -> (f64, f64, f64) {
    let bx = f64::from(p.cell.0 >> 24);
    let by = f64::from((p.cell.0 >> 16) & 0xFF);
    (
        bx * BLOCK + f64::from(p.frame.origin.x),
        by * BLOCK + f64::from(p.frame.origin.y),
        f64::from(p.frame.origin.z),
    )
}

/// The map coordinates of an outdoor position: `(ns, ew)`.
#[must_use]
pub fn coords(p: &Position) -> Option<(f64, f64)> {
    outdoors(p.cell).then(|| {
        let (gx, gy, _) = global(p);
        (gy / UNIT - ORIGIN, gx / UNIT - ORIGIN)
    })
}

/// Map units from the world's corner to the origin the world map measures from: the radar's
/// origin, less half a cell, so a point's map coordinates round to the radar's rather than cut
/// down to them.
pub const MAP_ORIGIN: f64 = 101.95;

/// The outdoor position the world map names `(ns, ew)`, at height `z`: the exact inverse of the
/// map's own measure, where [`from_coords`] reads the radar's.
#[must_use]
pub fn from_map(ns: f64, ew: f64, z: f64) -> Option<Position> {
    from_coords(ns + MAP_ORIGIN - ORIGIN, ew + MAP_ORIGIN - ORIGIN, z)
}

/// The outdoor position at map coordinates `(ns, ew)`, at height `z`.
#[must_use]
pub fn from_coords(ns: f64, ew: f64, z: f64) -> Option<Position> {
    let gx = (ew + ORIGIN) * UNIT;
    let gy = (ns + ORIGIN) * UNIT;
    if !(0.0..BLOCK * 255.0).contains(&gx) || !(0.0..BLOCK * 255.0).contains(&gy) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (bx, by) = ((gx / BLOCK) as u32, (gy / BLOCK) as u32);
    let (ox, oy) = (gx - f64::from(bx) * BLOCK, gy - f64::from(by) * BLOCK);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (cx, cy) = ((ox / 24.0) as u32, (oy / 24.0) as u32);
    let cell = (bx << 24) | (by << 16) | (cx * 8 + cy + 1);
    #[allow(clippy::cast_possible_truncation)]
    Some(Position::new(
        CellId(cell),
        Frame::new(Vec3::new(ox as f32, oy as f32, z as f32), Quat::IDENTITY),
    ))
}

/// The distance between two positions in metres (3-D).
#[must_use]
pub fn distance(a: &Position, b: &Position) -> f64 {
    let (ax, ay, az) = global(a);
    let (bx, by, bz) = global(b);
    ((bx - ax).powi(2) + (by - ay).powi(2) + (bz - az).powi(2)).sqrt()
}

/// The distance on the ground (ignoring height), in metres.
#[must_use]
pub fn ground_distance(a: &Position, b: &Position) -> f64 {
    let (ax, ay, _) = global(a);
    let (bx, by, _) = global(b);
    ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt()
}

/// The heading from `a` toward `b`, in degrees clockwise from north.
#[must_use]
pub fn bearing(a: &Position, b: &Position) -> f64 {
    let (ax, ay, _) = global(a);
    let (bx, by, _) = global(b);
    dereth_primitives::num::math::atan2(bx - ax, by - ay)
        .to_degrees()
        .rem_euclid(360.0)
}

/// A position's heading, in degrees clockwise from north.
#[must_use]
pub fn heading(p: &Position) -> f64 {
    f64::from(dereth_primitives::frame::get_heading(&p.frame)).rem_euclid(360.0)
}

/// The signed difference `to − from` between two headings, in −180..180.
#[must_use]
pub fn turn(from: f64, to: f64) -> f64 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

/// A position as plugins read it: `{ cell, x, y, z, heading, ns, ew }`, the map coordinates only
/// outdoors.
#[must_use]
pub fn to_value(p: &Position) -> Value {
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let mut v = Value::map()
        .with("cell", p.cell.0)
        .with("x", round(f64::from(p.frame.origin.x)))
        .with("y", round(f64::from(p.frame.origin.y)))
        .with("z", round(f64::from(p.frame.origin.z)))
        .with("heading", round(heading(p)));
    if let Some((ns, ew)) = coords(p) {
        v = v.with("ns", round(ns)).with("ew", round(ew));
    }
    v
}

/// A place a plugin named (see the module documentation).
///
/// # Errors
/// Neither form, or numbers out of the world.
pub fn from_value(v: &Value) -> Result<Position, CallError> {
    from_fields(&|k| v.get(k))
}

/// A place read field by field from `get`: a place's own table, or one point of a packed list
/// ([`Points`]).
///
/// # Errors
/// Neither form, or numbers out of the world.
pub fn from_fields<'a>(get: &dyn Fn(&str) -> &'a Value) -> Result<Position, CallError> {
    let num = |k: &str| get(k).as_f64();
    if let (Some(ns), Some(ew)) = (num("ns"), num("ew")) {
        return from_coords(ns, ew, num("z").unwrap_or(0.0))
            .ok_or_else(|| CallError::BadArgs(format!("{ns}, {ew} is not on the map")));
    }
    let cell = get("cell")
        .as_i64()
        .and_then(|c| u32::try_from(c).ok())
        .ok_or_else(|| {
            CallError::BadArgs(
                "a place is { ns = …, ew = … } or { cell = …, x = …, y = …, z = … }".into(),
            )
        })?;
    #[allow(clippy::cast_possible_truncation)]
    let at = |k: &str| num(k).unwrap_or(0.0) as f32;
    Ok(Position::new(
        CellId(cell),
        Frame::new(Vec3::new(at("x"), at("y"), at("z")), Quat::IDENTITY),
    ))
}

/// The lists a packed list of points may hold, one for each field of a point.
const PACKED_FIELDS: [&str; 6] = ["ns", "ew", "cell", "x", "y", "z"];

/// A list of points as a plugin gives it: a list of places, each a table of its own, or the same
/// points **packed**, one table of parallel lists of numbers, a list for each field of a point:
/// `{ ns = {…}, ew = {…} }` (map coordinates), `{ cell = {…}, x = {…}, y = {…} }` (cells and
/// offsets) and, where a point may be in the frame of the player's landblock, `{ x = {…},
/// y = {…} }`; each with a `z` list of heights or without one. Point `i` of a packed list is the
/// place whose fields are the lists' entries `i`. A plain list is a list and a packed one a map,
/// so neither is taken for the other.
#[derive(Debug, Clone)]
pub enum Points<'a> {
    /// A list of places.
    Plain(&'a [Value]),
    /// Parallel lists, each a field's numbers, all as long.
    Packed {
        fields: Vec<(&'a str, &'a [Value])>,
        len: usize,
    },
}

impl<'a> Points<'a> {
    /// The points `v` gives, or `None` where it is neither a list nor a table of lists (the
    /// caller says what it takes). `landblock`: whether a point may be in the player's
    /// landblock's frame, `{ x, y, z }`.
    ///
    /// # Errors
    /// A packed list with a field that is not a point's, a field that is not a list of numbers
    /// (a cell's a list of cell ids), a form that is not one of the three, or lists of different
    /// lengths.
    pub fn of(v: &'a Value, landblock: bool) -> Option<Result<Self, CallError>> {
        if let Some(list) = v.as_list() {
            return Some(Ok(Self::Plain(list)));
        }
        let map = v.as_map()?;
        Some(Self::packed(map, landblock))
    }

    fn packed(
        map: &'a std::collections::BTreeMap<String, Value>,
        landblock: bool,
    ) -> Result<Self, CallError> {
        let bad = |why: String| CallError::BadArgs(why);
        let mut fields = Vec::with_capacity(map.len());
        for (k, v) in map {
            if !PACKED_FIELDS.contains(&k.as_str()) {
                return Err(bad(format!("packed points have no field {k:?}")));
            }
            let list = v
                .as_list()
                .ok_or_else(|| bad(format!("packed points' {k} is a list of numbers")))?;
            let cell = k == "cell";
            let fits = |n: &Value| {
                if cell {
                    n.as_i64().is_some_and(|c| u32::try_from(c).is_ok())
                } else {
                    n.as_f64().is_some_and(f64::is_finite)
                }
            };
            if let Some(i) = list.iter().position(|n| !fits(n)) {
                return Err(bad(format!(
                    "packed points' {k}[{}] is not {}",
                    i + 1,
                    if cell { "a cell id" } else { "a number" }
                )));
            }
            fields.push((k.as_str(), list));
        }
        let has = |k: &str| fields.iter().any(|(f, _)| *f == k);
        let form = if has("ns") || has("ew") {
            has("ns") && has("ew") && !has("cell") && !has("x") && !has("y")
        } else if has("cell") {
            has("x") && has("y")
        } else {
            landblock && has("x") && has("y")
        };
        if !form {
            return Err(bad(if landblock {
                "packed points are lists of ns and ew, of cell, x and y, or of x and y, each with \
                 z or without"
                    .to_owned()
            } else {
                "packed points are lists of ns and ew, or of cell, x and y, each with z or without"
                    .to_owned()
            }));
        }
        let (first, len) = (fields[0].0, fields[0].1.len());
        if let Some((k, l)) = fields.iter().find(|(_, l)| l.len() != len) {
            return Err(bad(format!(
                "packed points' lists are not all as long: {first} has {len}, {k} {}",
                l.len()
            )));
        }
        Ok(Self::Packed { fields, len })
    }

    /// How many points there are.
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Plain(list) => list.len(),
            Self::Packed { len, .. } => *len,
        }
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Field `key` of point `i` (from 0): its table's, or its list's entry `i`; nil where it has
    /// none.
    #[must_use]
    pub fn field(&self, i: usize, key: &str) -> &'a Value {
        static NIL: Value = Value::Nil;
        match self {
            Self::Plain(list) => list.get(i).map_or(&NIL, |p| p.get(key)),
            Self::Packed { fields, .. } => fields
                .iter()
                .find(|(f, _)| *f == key)
                .and_then(|(_, l)| l.get(i))
                .unwrap_or(&NIL),
        }
    }

    /// Each point, as a place.
    ///
    /// # Errors
    /// A point that is neither form of a place, or one out of the world.
    pub fn places(&self) -> Result<Vec<Position>, CallError> {
        (0..self.len())
            .map(|i| from_fields(&|k| self.field(i, k)))
            .collect()
    }
}

/// How far apart the game's map may mark a town and the world's record may stand it, metres: a map
/// note marks a town to a tenth of a map unit, often at its middle, and the world's record stands
/// it where its people or its way in are, at most about 700 metres from the note.
const SAME_TOWN: f64 = 1000.0;

/// The words of a name, lower case, letters and digits alone: `Qalaba'r` and `Qalabar` are one,
/// and `Al-Arqas` is two words.
fn name_words(name: &str) -> Vec<String> {
    name.split(|c: char| c.is_whitespace() || c == '-')
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether one name's words run, in order, within the other's: `Fiun` and `Fiun Outpost`,
/// `Freehold` and `MacNiall's Freehold`.
fn names_agree(a: &[String], b: &[String]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    !short.is_empty() && long.windows(short.len()).any(|w| w == short)
}

/// The game's map's towns and landmarks in `map` that the world's record in `store` also keeps, as
/// pairs of their indexes in each: a town or landmark of the store, outdoors, whose name agrees
/// with the map's (the same words, or one's words within the other's, without case or
/// punctuation) and that stands within [`SAME_TOWN`] metres of the map's mark. Each is paired
/// once, the nearest first.
#[must_use]
pub fn same_towns(
    map: &[dereth_client_contract::panels::map::MapPlace],
    store: Option<&dereth_navigation::PlaceStore>,
) -> Vec<(usize, usize)> {
    use dereth_client_contract::panels::map::MapPlaceKind;
    use dereth_navigation::PlaceKind;
    let Some(store) = store else {
        return Vec::new();
    };
    let kept: Vec<(usize, (f64, f64), Vec<String>)> = store
        .places()
        .iter()
        .enumerate()
        .filter(|(_, p)| matches!(p.kind, PlaceKind::Town | PlaceKind::Landmark))
        .filter(|(_, p)| coords(&p.at).is_some())
        .map(|(i, p)| {
            let (x, y, _) = global(&p.at);
            (i, (x, y), name_words(&p.name))
        })
        .collect();
    if kept.is_empty() {
        return Vec::new();
    }
    let mut near: Vec<(f64, usize, usize)> = Vec::new();
    for (m, p) in map.iter().enumerate() {
        if !matches!(p.kind, MapPlaceKind::Town | MapPlaceKind::Landmark) {
            continue;
        }
        let Some(at) = from_map(p.ns, p.ew, 0.0) else {
            continue;
        };
        let (x, y, _) = global(&at);
        let words = name_words(&p.name);
        for (s, (sx, sy), sw) in &kept {
            // Compared squared, nearest first all the same.
            let d = (sx - x) * (sx - x) + (sy - y) * (sy - y);
            if d <= SAME_TOWN * SAME_TOWN && names_agree(&words, sw) {
                near.push((d, m, *s));
            }
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut map_taken, mut store_taken) = (Vec::new(), Vec::new());
    let mut out = Vec::new();
    for (_, m, s) in near {
        if !map_taken.contains(&m) && !store_taken.contains(&s) {
            map_taken.push(m);
            store_taken.push(s);
            out.push((m, s));
        }
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::{bearing, coords, distance, from_coords, from_map, global, turn};

    #[test]
    fn map_coordinates_name_the_cell_the_radar_shows_them_for_and_read_back() {
        // Holtburg's landblock 0xA9B4: the radar shows 42.2N 33.8E in its first cell.
        let p = from_coords(42.2, 33.8, 0.0).expect("on the map");
        assert_eq!(p.cell.0 >> 16, 0xA9B4);
        let (ns, ew) = coords(&p).expect("outdoors");
        assert!((ns - 42.2).abs() < 1e-3 && (ew - 33.8).abs() < 1e-3);
        assert!(from_coords(200.0, 0.0, 0.0).is_none());
    }

    /// Behaviour: none (tooling: the host reads the world map's place coordinates back to the spot
    /// they were measured at)
    #[test]
    fn a_place_the_world_map_measures_reads_back_to_the_spot_it_was_measured_at() {
        // A building 100 m east and 60 m north in Holtburg's landblock, as the map measures it.
        let (gx, gy) = (
            f64::from(0xA9u32) * 192.0 + 100.0,
            f64::from(0xB4u32) * 192.0 + 60.0,
        );
        let (ns, ew) = (gy / 240.0 - 101.95, gx / 240.0 - 101.95);
        let p = from_map(ns, ew, 0.0).expect("on the map");
        let (x, y, _) = global(&p);
        assert!(
            (x - gx).abs() < 0.01 && (y - gy).abs() < 0.01,
            "{x} {y} against {gx} {gy}"
        );
        // Read the radar's way it is half a cell off on each axis.
        let off = global(&from_coords(ns, ew, 0.0).expect("on the map"));
        assert!(((off.0 - gx).abs() - 12.0).abs() < 0.01);
    }

    #[test]
    fn distance_and_bearing_cross_landblocks() {
        let a = from_coords(0.0, 0.0, 0.0).expect("a");
        let north = from_coords(1.0, 0.0, 0.0).expect("north");
        let east = from_coords(0.0, 1.0, 0.0).expect("east");
        assert!((distance(&a, &north) - 240.0).abs() < 0.01);
        assert!(bearing(&a, &north).abs() < 0.01);
        assert!((bearing(&a, &east) - 90.0).abs() < 0.01);
        assert!((turn(350.0, 10.0) - 20.0).abs() < 1e-9);
        assert!((turn(10.0, 350.0) + 20.0).abs() < 1e-9);
    }
}
