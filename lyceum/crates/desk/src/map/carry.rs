//! Things held over the world: where they stand while they are, and the act that stands them there
//! once they are let go.

use std::collections::HashMap;

use dereth_primitives::num::math;
use dereth_primitives::{Frame, Quat, Vec3};
use glam::{DVec2, DVec3};
use lyceum_annals::{ItemId, Turn, What};
use lyceum_stage::{outdoors, world, Hit, Stage, Thing};
use toml::Value;

use super::found::LINKS;
use super::places::{stands, Spot, TURN};
use super::sight::World;
use crate::panel::Now;
use crate::thing::value;

/// How high above what is under it a thing may be and still stand on it, in meters: on a table,
/// not on a roof. One that stands on something goes on doing so wherever it is moved.
const ON: f64 = 2.0;
/// The number the view knows something by that the world hasn't got yet.
const NEW: u64 = u64::MAX;
/// What ties a thing to others that stand somewhere: another one like it has none of its ties.
const TIES: [&str; 2] = [LINKS, "link_child"];

/// One thing that is held.
#[derive(Clone, Copy, Debug)]
struct Carried {
    /// Its number here when the world has it, and what it is.
    is: Option<(u32, ItemId)>,
    number: u64,
    thing: Thing,
    /// Where it stood.
    at: DVec3,
    /// How high what it stood on is, when it stood on something.
    on: Option<f64>,
}

/// Things that are held, and how far they were moved and turned together.
#[derive(Clone, Debug)]
pub(super) struct Carry {
    all: Vec<Carried>,
    /// What they turn around.
    pub middle: DVec3,
    /// How far they are moved over the ground, and how much higher the ground is there.
    pub by: DVec2,
    pub rise: f64,
    /// How far they are raised.
    pub up: f64,
    /// How far they are turned, in degrees clockwise.
    pub turn: f64,
    /// Whether they keep to the ground they are moved over; from a side they are moved freely.
    pub grounded: bool,
}

/// Where a thing is held: in which cell, where in its landblock's meters, and how turned.
#[derive(Clone, Copy, Debug)]
struct Place {
    cell: u32,
    at: DVec3,
    turn: [f64; 4],
}

impl Carry {
    /// Takes the things `all`, which stand in the month `at`; nothing when there are none.
    pub fn take(world: &World, all: &[u32], at: u16) -> Option<Self> {
        let all: Vec<Carried> = all
            .iter()
            .filter_map(|n| {
                let (number, thing) = world.places.thing(*n, at)?;
                let item = world.places.item(*n)?;
                let place = place(&thing);
                let on = world.stage.under(place).map(|h| height(&h));
                Some(Carried {
                    is: Some((*n, item)),
                    number,
                    thing,
                    at: place,
                    on: on.filter(|on| place.z - on < ON),
                })
            })
            .collect();
        Self::of(all)
    }

    /// Takes something new that looks like `thing`, on the ground at `at` in `cell`.
    pub fn new(thing: Thing, (cell, at): (u32, Vec3), turn: f64) -> Self {
        let frame = Frame::new(at, Quat::new(1.0, 0.0, 0.0, 0.0));
        let thing = Thing {
            cell,
            frame,
            ..thing
        };
        let at = place(&thing);
        let one = Carried {
            is: None,
            number: NEW,
            thing,
            at,
            on: Some(at.z),
        };
        Self {
            all: vec![one],
            middle: at,
            by: DVec2::ZERO,
            rise: 0.0,
            up: 0.0,
            turn,
            grounded: true,
        }
    }

    fn of(all: Vec<Carried>) -> Option<Self> {
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for c in &all {
            (low, high) = (low.min(c.at), high.max(c.at));
        }
        let middle = match &all[..] {
            [] => return None,
            // To the hair, so that turning it doesn't move it.
            [one] => one.at,
            _ => (low + high) * 0.5,
        };
        Some(Self {
            all,
            middle,
            by: DVec2::ZERO,
            rise: 0.0,
            up: 0.0,
            turn: 0.0,
            grounded: true,
        })
    }

    /// Whether anything of it is otherwise than when it was taken.
    pub fn is_moved(&self) -> bool {
        self.by != DVec2::ZERO || self.up != 0.0 || self.turn != 0.0
    }

    /// Where what they turn around is now.
    pub fn center(&self) -> DVec3 {
        self.middle + self.by.extend(self.rise + self.up)
    }

    /// Which way the first of them looks now, in degrees clockwise from north.
    pub fn heading(&self) -> f64 {
        let first = self.all.first();
        first.map_or(0.0, |c| heading(c.thing.frame.rotation) + self.turn)
    }

    /// What things that stand so would turn around, and which way the first of them looks.
    pub fn middle_of<'a>(mut spots: impl Iterator<Item = &'a Spot>) -> Option<(DVec3, f64)> {
        let first = spots.next()?;
        let at = stands(first);
        let (low, high) = spots
            .map(stands)
            .fold((at, at), |(low, high), at| (low.min(at), high.max(at)));
        Some(((low + high) * 0.5, heading(first.frame.rotation)))
    }

    /// What is held, as the view stands it.
    pub fn held(&self, stage: &Stage) -> Vec<(Option<u32>, u64, Thing)> {
        self.all
            .iter()
            .map(|c| {
                let p = self.place(c, stage);
                // LINT-OK: places are floats of this size in the game.
                #[allow(clippy::cast_possible_truncation)]
                let (at, [w, x, y, z]) = (p.at.as_vec3(), p.turn.map(|v| v as f32));
                let frame = Frame::new(Vec3::new(at.x, at.y, at.z), Quat::new(w, x, y, z));
                let thing = Thing {
                    cell: p.cell,
                    frame,
                    ..c.thing
                };
                (c.is.map(|i| i.0), c.number, thing)
            })
            .collect()
    }

    /// Where `c` stands now.
    fn place(&self, c: &Carried, stage: &Stage) -> Place {
        let (sin, cos) = math::sin_cos(-self.turn.to_radians());
        let v = c.at - self.middle;
        let around = DVec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
        let to = self.middle.truncate() + around + self.by;
        let turn = if self.turn == 0.0 {
            let q = c.thing.frame.rotation;
            [q.w, q.x, q.y, q.z].map(f64::from)
        } else {
            turned(c.thing.frame.rotation, self.turn)
        };
        let mut at = to.extend(c.at.z + self.up);
        let on = c.on.filter(|_| self.grounded);
        let under = on.and_then(|on| Some((on, floor(stage, to.extend(on + self.rise))?)));
        let cell = if to.distance(c.at.truncate()) < 1e-6 {
            c.thing.cell
        } else if let Some((on, hit)) = under {
            at.z += height(&hit) - on;
            hit.cell
        } else {
            cell(c.thing.cell, stage, at)
        };
        Place {
            cell,
            at: at - world(cell, Vec3::ZERO),
            turn,
        }
    }

    /// What stands them where they are now; nothing when they stand so already.
    ///
    /// # Errors
    /// No number to be had for something new.
    pub fn act(&self, now: &Now<'_>, stage: &Stage) -> Result<Option<What>, String> {
        let mut all = Vec::new();
        for c in &self.all {
            let place = self.place(c, stage);
            let Some(t) = c.is.and_then(|i| now.look(i.1)) else {
                continue;
            };
            let fields = fields(now, &t.own, t.kind, Some(&t), &place);
            if !fields.is_empty() {
                all.push(What::Set {
                    item: t.own.clone(),
                    fields,
                });
            }
        }
        Ok(one(all))
    }

    /// What puts down one of the class `class` where it is held.
    ///
    /// # Errors
    /// No number to be had for it.
    pub fn put(&self, now: &Now<'_>, stage: &Stage, class: i64) -> Result<What, String> {
        let schema = now.schema();
        let kind = (0..schema.kinds.len())
            .filter_map(|k| u8::try_from(k).ok())
            .find(|k| schema.stands(*k).is_some())
            .ok_or("this world has no placements")?;
        let place = self.all.first().map(|c| self.place(c, stage));
        let place = place.ok_or("nothing is being placed")?;
        let item = Numbers::default().next(now, kind, place.cell)?;
        let mut fields = fields(now, &item, kind, None, &place);
        if let Some([_, _, what]) = schema.stands(kind) {
            fields.push(Turn {
                field: what.to_owned(),
                now: Some(Value::Integer(class)),
                ..Turn::default()
            });
        }
        Ok(What::Make {
            item,
            like: None,
            fields,
        })
    }

    /// What makes another of each where they are now, and the names of the new ones.
    ///
    /// # Errors
    /// No number to be had for one of them.
    pub fn again(
        &self,
        now: &Now<'_>,
        stage: &Stage,
    ) -> Result<Option<(What, Vec<String>)>, String> {
        let (mut all, mut names) = (Vec::new(), Vec::new());
        let mut numbers = Numbers::default();
        for c in &self.all {
            let place = self.place(c, stage);
            let Some(t) = c.is.and_then(|i| now.look(i.1)) else {
                continue;
            };
            let item = numbers.next(now, t.kind, place.cell)?;
            let mut fields = fields(now, &item, t.kind, Some(&t), &place);
            let view = now.view();
            let ties = TIES.iter().filter(|f| value(&view, &t.state, f).is_some());
            fields.extend(ties.map(|f| Turn {
                field: (*f).to_owned(),
                ..Turn::default()
            }));
            names.push(item.clone());
            all.push(What::Make {
                item,
                like: Some(t.own.clone()),
                fields,
            });
        }
        Ok(one(all).map(|what| (what, names)))
    }
}

/// Several acts as one.
fn one(mut all: Vec<What>) -> Option<What> {
    match all.len() {
        0 => None,
        1 => all.pop(),
        _ => Some(What::Several(all)),
    }
}

/// Numbers for new things, no two of them the same.
#[derive(Default)]
struct Numbers(HashMap<u32, i64>);

impl Numbers {
    /// The name of a new thing of `kind` that stands in `cell`: under the first of its landblock's
    /// numbers for what is added to a world that nothing ever had.
    fn next(&mut self, now: &Now<'_>, kind: u8, cell: u32) -> Result<String, String> {
        /// Where the numbers of what stands begin, and which of a landblock's are for what is
        /// added.
        const FIRST: i64 = 0x7000_0000;
        const ADDED: std::ops::RangeInclusive<i64> = 0x800..=0xFFF;
        let block = cell >> 16;
        let own = FIRST | i64::from(block) << 12;
        let from = self.0.get(&block).copied().unwrap_or(own | ADDED.start());
        let number = now.view().free_number(kind, from..=own | ADDED.end());
        let name = number.and_then(|n| {
            self.0.insert(block, n + 1);
            now.schema().numbered(kind, n)
        });
        name.ok_or_else(|| {
            format!(
                "landblock {block:04X} is full: no free ID for another \
                                    placement"
            )
        })
    }
}

/// The fields of the thing `own` of `kind` that stand it at `place`: those that read otherwise in
/// `was`, or all of them for one that is new.
fn fields(
    now: &Now<'_>,
    own: &str,
    kind: u8,
    was: Option<&crate::thing::Thing>,
    place: &Place,
) -> Vec<Turn> {
    let schema = now.schema();
    let Some([cell, at, _]) = schema.stands(kind) else {
        return Vec::new();
    };
    let view = now.view();
    let is_new = was.is_none_or(|t| t.own != own);
    let read = |field: &str| was.and_then(|t| value(&view, &t.state, field));
    let mut out = Vec::new();
    let mut put = |field: &str, now: Value| {
        out.push(Turn {
            field: field.to_owned(),
            was: read(field)
                .filter(|_| !is_new)
                .map(lyceum_annals::Val::to_toml),
            now: Some(now),
            since: None,
        });
    };
    let stands = i64::from(place.cell);
    if is_new || read(cell).and_then(lyceum_annals::Val::int) != Some(stands) {
        put(cell, Value::Integer(stands));
    }
    // To a millimeter, and a turn to what the game's own numbers hold.
    let numbers = |field: &str| -> Option<Vec<f64>> {
        let list = read(field)?.list()?;
        list.iter().map(lyceum_annals::Val::number).collect()
    };
    if let Some(v) = near(numbers(at), &place.at.to_array(), 1e3, is_new) {
        put(at, v);
    }
    if schema.can_have(kind, TURN) {
        // One that says nothing of it looks north.
        let was = numbers(TURN).unwrap_or_else(|| vec![1.0, 0.0, 0.0, 0.0]);
        if let Some(v) = near(Some(was), &place.turn, 1e6, is_new) {
            put(TURN, v);
        }
    }
    out
}

/// The numbers `now` to so many parts of one, each as it was where it still is; nothing when all of
/// them are.
fn near(was: Option<Vec<f64>>, now: &[f64], parts: f64, always: bool) -> Option<Value> {
    let was = was.unwrap_or_default();
    let mut moved = always || was.len() != now.len();
    let all = now.iter().enumerate().map(|(i, now)| {
        let old = was
            .get(i)
            .copied()
            .filter(|w| (w - now).abs() < 0.75 / parts);
        moved |= old.is_none();
        Value::Float(old.unwrap_or_else(|| (now * parts).round() / parts + 0.0))
    });
    let all: Vec<Value> = all.collect();
    moved.then_some(Value::Array(all))
}

/// Where `thing` stands in the world.
fn place(thing: &Thing) -> DVec3 {
    world(thing.cell, thing.frame.origin)
}

/// Which way what is turned by `q` looks, in degrees clockwise from north: to where the north of
/// its model points.
fn heading(q: Quat) -> f64 {
    let [w, x, y, z] = [q.w, q.x, q.y, q.z].map(f64::from);
    let (east, north) = (2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z));
    math::atan2(east, north).to_degrees()
}

/// How high what was met is.
fn height(hit: &Hit) -> f64 {
    f64::from(hit.at.z)
}

/// What is under `at`; where the way there goes up, what is a little above it, or the ground.
fn floor(stage: &Stage, at: DVec3) -> Option<Hit> {
    /// How much a stair or a slope goes up at once, in meters.
    const STAIR: f64 = 2.5;
    let above = || stage.under(at + DVec3::Z * STAIR);
    stage.under(at).or_else(above).or_else(|| {
        let (z, _) = stage.ground(at.truncate())?;
        stage.under(at.truncate().extend(f64::from(z)))
    })
}

/// The cell `at` is in, for something that was in the cell `was` and stands on nothing there: the
/// room under it when it was in one, or where it was when no other is known.
fn cell(was: u32, stage: &Stage, at: DVec3) -> u32 {
    if was & 0xFFFF < 0x100 {
        return outdoors(at).0;
    }
    stage.under(at).map_or(was, |hit| hit.cell)
}

/// `q` turned by so many degrees clockwise, as seen from above.
fn turned(q: Quat, by: f64) -> [f64; 4] {
    let (s, c) = math::sin_cos((-by * 0.5).to_radians());
    let [w, x, y, z] = [q.w, q.x, q.y, q.z].map(f64::from);
    let out = [c * w - s * z, c * x - s * y, c * y + s * x, c * z + s * w];
    let long = out.iter().map(|v| v * v).sum::<f64>().sqrt();
    if long > 0.0 {
        out.map(|v| v / long)
    } else {
        [1.0, 0.0, 0.0, 0.0]
    }
}
