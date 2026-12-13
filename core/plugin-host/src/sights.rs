//! Lines of sight (`nav.sight`, `nav.sights`): many in one call, with what each asks of the line
//! (its ends' heights, a margin kept from what would block it, creatures blocking it), each
//! answered from the frame's world, and a budget of tests each frame.

use dereth_client_runtime::frame_hook::SightAsk;
use dereth_plugin_api::engine::CallError;
use dereth_plugin_api::{HostCapability, Value};
use dereth_primitives::{ObjectId, Position};

use crate::calls::Call;
use crate::places::{raised, SIGHT_HEIGHT};

/// The most targets one `nav.sights` call looks at.
pub const TARGETS_PER_CALL: usize = 64;

/// The most lines of sight one plugin tests in a frame, `nav.sight` and `nav.sights` together.
pub const SIGHTS_PER_FRAME: usize = 128;

/// A ray's radius when a call names none, and the narrowest and widest it may be, metres.
pub const DEFAULT_RAY_RADIUS: f64 = 0.15;
pub const MIN_RAY_RADIUS: f64 = 0.05;
pub const MAX_RAY_RADIUS: f64 = 0.5;

/// The longest straight walk `nav.walkable` looks along, metres, and the lines of sight it costs.
pub const MAX_WALK: f64 = 48.0;

/// The farthest a shot looks along the ground, metres.
pub const MAX_SHOT: f64 = 100.0;
/// The fastest a shot may be launched, metres a second.
pub const MAX_SHOT_SPEED: f64 = 200.0;
/// A shot's sphere, metres, unless asked otherwise.
pub const DEFAULT_SHOT_RADIUS: f64 = 0.1;
/// About how long each part of an arc swept as one line of sight is, metres.
pub const SHOT_SEGMENT: f64 = 2.5;
/// The fewest and the most lines of sight an arc is swept as.
pub const MIN_SHOT_SEGMENTS: u32 = 6;
/// See [`MIN_SHOT_SEGMENTS`].
pub const MAX_SHOT_SEGMENTS: u32 = 24;
pub const WALK_COST: usize = 4;

/// How far from a place `nav.stand` looks for one to stand when a call says nothing, and at most,
/// metres.
pub const DEFAULT_WITHIN: f64 = 2.0;
pub const MAX_WITHIN: f64 = 10.0;

/// The highest an end of a line of sight is raised above its ground, metres.
const MAX_HEIGHT: f64 = 3.0;

/// What a line of sight is asked to be, from a call's `opts`.
struct Opts {
    from: Option<Value>,
    height: f64,
    target_height: f64,
    margin: f64,
    creatures: bool,
}

fn bad(msg: impl Into<String>) -> CallError {
    CallError::BadArgs(msg.into())
}

impl Opts {
    fn read(v: Option<&Value>) -> Result<Self, CallError> {
        let v = v.cloned().unwrap_or(Value::Nil);
        let metres = |key: &str, default: f64, most: f64| -> Result<f64, CallError> {
            match v.get(key) {
                Value::Nil => Ok(default),
                n => n
                    .as_f64()
                    .filter(|m| (0.0..=most).contains(m))
                    .ok_or_else(|| {
                        bad(format!(
                            "a line of sight's {key} is metres from 0 to {most}"
                        ))
                    }),
            }
        };
        Ok(Self {
            from: Some(v.get("from").clone()).filter(|f| !f.is_nil()),
            height: metres("height", SIGHT_HEIGHT, MAX_HEIGHT)?,
            target_height: metres("target_height", SIGHT_HEIGHT, MAX_HEIGHT)?,
            margin: metres(
                "margin",
                0.0,
                f64::from(dereth_client_runtime::sight::MAX_MARGIN),
            )?,
            creatures: match v.get("creatures") {
                Value::Nil => false,
                c => c
                    .as_bool()
                    .ok_or_else(|| bad("a line of sight's creatures is true or false"))?,
            },
        })
    }
}

impl Call<'_, '_> {
    /// One line of sight from the plugin's budget for this frame: whether there is one left.
    fn spend_sight(&mut self) -> bool {
        self.spend_sights(1)
    }

    /// `n` lines of sight from the plugin's budget for this frame: whether there are that many
    /// left (none are spent when there are not).
    fn spend_sights(&mut self, n: usize) -> bool {
        let now = self.now();
        let (frame, used) = &mut self.slot.sights;
        if *frame != now {
            *frame = now;
            *used = 0;
        }
        if *used + n > SIGHTS_PER_FRAME {
            return false;
        }
        *used += n;
        true
    }

    /// An end of a ray or a walk: an object where it stands, or a place at its own height.
    fn end_of(&self, v: Option<&Value>, what: &str) -> Result<Option<Position>, CallError> {
        match v {
            Some(v) if !v.is_nil() => Ok(self.sight_end(v)?.0),
            _ => Err(bad(format!("{what} goes from and to an object or a place"))),
        }
    }

    /// `nav.ray(from, to, opts)`: where a ray first meets something.
    pub(crate) fn ray(&mut self, args: &[Value]) -> Result<Value, CallError> {
        self.capability("nav.ray", HostCapability::NavPath)?;
        let from = self.end_of(args.first(), "nav.ray")?;
        let to = self.end_of(args.get(1), "nav.ray")?;
        let opts = args.get(2).cloned().unwrap_or(Value::Nil);
        let radius = match opts.get("radius") {
            Value::Nil => DEFAULT_RAY_RADIUS,
            r => r
                .as_f64()
                .filter(|r| (MIN_RAY_RADIUS..=MAX_RAY_RADIUS).contains(r))
                .ok_or_else(|| {
                    bad(format!(
                        "a ray's radius is metres from {MIN_RAY_RADIUS} to {MAX_RAY_RADIUS}"
                    ))
                })?,
        };
        let (Some(from), Some(to)) = (from, to) else {
            return Ok(Value::Nil);
        };
        if !self.spend_sight() {
            return Ok(Value::map().with("busy", true));
        }
        #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres from 0.05 to 0.5
        let hit = self.frame("nav.ray")?.places.ray(&from, &to, radius as f32);
        Ok(match hit {
            None => Value::Nil,
            Some(None) => Value::map().with("clear", true),
            Some(Some(hit)) => {
                use dereth_client_runtime::frame_hook::RayWhat;
                let mut v = Value::map()
                    .with("clear", false)
                    .with("at", crate::places::to_value(&hit.at));
                v = match hit.what {
                    RayWhat::Ground => v.with("what", "ground"),
                    RayWhat::Wall => v.with("what", "wall"),
                    RayWhat::Object(id) => v.with("what", "object").with("object", i64::from(id.0)),
                };
                if let Some(n) = hit.normal {
                    let round = |x: f32| (f64::from(x) * 1000.0).round() / 1000.0;
                    v = v.with(
                        "normal",
                        Value::map()
                            .with("x", round(n.x))
                            .with("y", round(n.y))
                            .with("z", round(n.z)),
                    );
                }
                v
            }
        })
    }

    /// `nav.shot(from, to, opts)`: whether a projectile launched from one place reaches another,
    /// along what arc, and whether the arc is clear.
    pub(crate) fn shot(&mut self, args: &[Value]) -> Result<Value, CallError> {
        self.capability("nav.shot", HostCapability::NavPath)?;
        let from = self.end_of(args.first(), "nav.shot")?;
        let to = self.end_of(args.get(1), "nav.shot")?;
        let opts = args.get(2).cloned().unwrap_or(Value::Nil);
        let flag = |key: &str| -> Result<bool, CallError> {
            match opts.get(key) {
                Value::Nil => Ok(false),
                v => v
                    .as_bool()
                    .ok_or_else(|| bad(format!("a shot's {key} is true or false"))),
            }
        };
        let straight = flag("straight")?;
        let high = flag("high")?;
        let speed = match opts.get("speed") {
            Value::Nil if straight => None,
            Value::Nil => return Err(bad("a shot that falls is launched at a speed")),
            v => Some(
                v.as_f64()
                    .filter(|s| *s > 0.0 && *s <= MAX_SHOT_SPEED)
                    .ok_or_else(|| {
                        bad(format!(
                            "a shot's speed is metres a second, more than 0 and at most {MAX_SHOT_SPEED}"
                        ))
                    })?,
            ),
        };
        let metres = |key: &str, default: f64, low: f64, most: f64| -> Result<f64, CallError> {
            match opts.get(key) {
                Value::Nil => Ok(default),
                v => v
                    .as_f64()
                    .filter(|m| (low..=most).contains(m))
                    .ok_or_else(|| bad(format!("a shot's {key} is metres from {low} to {most}"))),
            }
        };
        let radius = metres(
            "radius",
            DEFAULT_SHOT_RADIUS,
            MIN_RAY_RADIUS,
            MAX_RAY_RADIUS,
        )?;
        let height = metres("height", SIGHT_HEIGHT, 0.0, MAX_HEIGHT)?;
        let target_height = metres("target_height", SIGHT_HEIGHT, 0.0, MAX_HEIGHT)?;
        let (Some(from), Some(to)) = (from, to) else {
            return Ok(Value::Nil);
        };
        let start = raised(&from, height);
        let end = raised(&to, target_height);
        let (sx, sy, sz) = crate::places::global(&start);
        let (ex, ey, ez) = crate::places::global(&end);
        let (dx, dy, h) = (ex - sx, ey - sy, ez - sz);
        let d = dereth_primitives::num::math::hypot(dx, dy);
        if d > MAX_SHOT {
            return Err(bad(format!(
                "nav.shot looks along at most {MAX_SHOT} metres"
            )));
        }
        let round = |x: f64, by: f64| (x * by).round() / by;
        // The arc, and the points it is swept between.
        let (mut v, points) = if straight {
            let mut v = Value::map()
                .with("reach", true)
                .with(
                    "angle",
                    round(
                        dereth_primitives::num::math::atan2(h, d).to_degrees(),
                        100.0,
                    ),
                )
                .with("apex", round(h.max(0.0), 1000.0));
            if let Some(s) = speed {
                v = v.with(
                    "seconds",
                    round(dereth_primitives::num::math::hypot(d, h) / s, 1000.0),
                );
            }
            (v, vec![start, end])
        } else {
            let Some(a) = crate::ballistics::arc(d, h, speed.unwrap_or_default(), high) else {
                return Ok(Value::map().with("reach", false));
            };
            // Segments of about a set length along the arc, within the bounds.
            let steps = 64;
            let mut length = 0.0;
            let mut last = (0.0, 0.0);
            for i in 1..=steps {
                #[allow(clippy::cast_lossless)] // LINT-OK: a small count
                let p = a.at(a.seconds * f64::from(i) / f64::from(steps));
                length += dereth_primitives::num::math::hypot(p.0 - last.0, p.1 - last.1);
                last = p;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // LINT-OK: bounded
            let n =
                ((length / SHOT_SEGMENT).ceil() as u32).clamp(MIN_SHOT_SEGMENTS, MAX_SHOT_SEGMENTS);
            let (ux, uy) = if d > 0.0 {
                (dx / d, dy / d)
            } else {
                (0.0, 0.0)
            };
            let points = (0..=n)
                .map(|i| {
                    if i == n {
                        return end;
                    }
                    let (along, up) = a.at(a.seconds * f64::from(i) / f64::from(n));
                    offset(&start, ux * along, uy * along, up)
                })
                .collect();
            let v = Value::map()
                .with("reach", true)
                .with("angle", round(a.angle.to_degrees(), 100.0))
                .with("apex", round(a.apex, 1000.0))
                .with("seconds", round(a.seconds, 1000.0));
            (v, points)
        };
        if !self.spend_sights(points.len() - 1) {
            return Ok(Value::map().with("busy", true));
        }
        #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres from 0.05 to 0.5
        let radius = radius as f32;
        let places = &self.frame("nav.shot")?.places;
        for pair in points.windows(2) {
            match places.ray(&pair[0], &pair[1], radius) {
                None => return Ok(Value::Nil),
                Some(None) => {}
                Some(Some(hit)) => {
                    use dereth_client_runtime::frame_hook::RayWhat;
                    v = v
                        .with("clear", false)
                        .with("at", crate::places::to_value(&hit.at));
                    return Ok(match hit.what {
                        RayWhat::Ground => v.with("what", "ground"),
                        RayWhat::Wall => v.with("what", "wall"),
                        RayWhat::Object(id) => {
                            v.with("what", "object").with("object", i64::from(id.0))
                        }
                    });
                }
            }
        }
        Ok(v.with("clear", true))
    }

    /// `nav.walkable(from, to)`: whether a body walking straight gets there.
    pub(crate) fn walkable(&mut self, args: &[Value]) -> Result<Value, CallError> {
        self.capability("nav.walkable", HostCapability::NavPath)?;
        let from = self.end_of(args.first(), "nav.walkable")?;
        let to = self.end_of(args.get(1), "nav.walkable")?;
        let (Some(from), Some(to)) = (from, to) else {
            return Ok(Value::Nil);
        };
        let (fx, fy, _) = crate::places::global(&from);
        let (tx, ty, _) = crate::places::global(&to);
        if dereth_primitives::num::math::hypot(tx - fx, ty - fy) > MAX_WALK {
            return Err(bad(format!(
                "nav.walkable looks along at most {MAX_WALK} metres"
            )));
        }
        if !self.spend_sights(WALK_COST) {
            return Ok(Value::map().with("busy", true));
        }
        Ok(
            match self.frame("nav.walkable")?.places.walk_straight(&from, &to) {
                None => Value::Nil,
                Some(seen) if seen.clear => Value::map().with("clear", true),
                Some(seen) => {
                    use dereth_client_runtime::frame_hook::WalkWhy;
                    let mut v = Value::map().with("clear", false);
                    if let Some(stop) = seen.stop {
                        v = v.with("stop", crate::places::to_value(&stop));
                    }
                    match seen.why {
                        Some(WalkWhy::Wall) => v.with("why", "wall"),
                        Some(WalkWhy::Drop) => v.with("why", "drop"),
                        Some(WalkWhy::Object(id)) => {
                            v.with("why", "object").with("object", i64::from(id.0))
                        }
                        None => v,
                    }
                }
            },
        )
    }

    /// `nav.stand(place, opts)`: the place a body is put down to stand at or near a place.
    pub(crate) fn stand(&mut self, args: &[Value]) -> Result<Value, CallError> {
        self.capability("nav.stand", HostCapability::NavPath)?;
        let at = self.end_of(args.first(), "nav.stand")?;
        let opts = args.get(1).cloned().unwrap_or(Value::Nil);
        let within = match opts.get("within") {
            Value::Nil => DEFAULT_WITHIN,
            w => w
                .as_f64()
                .filter(|w| *w > 0.0 && *w <= MAX_WITHIN)
                .ok_or_else(|| {
                    bad(format!(
                        "nav.stand's within is metres, more than 0 and at most {MAX_WITHIN}"
                    ))
                })?,
        };
        let Some(at) = at else {
            return Ok(Value::Nil);
        };
        if !self.spend_sight() {
            return Ok(Value::map().with("busy", true));
        }
        #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres up to 10
        let stood = self.frame("nav.stand")?.places.stand(&at, within as f32);
        Ok(match stood {
            None => Value::Nil,
            Some(None) => Value::map(),
            Some(Some(p)) => {
                let (ax, ay, az) = crate::places::global(&at);
                let (px, py, pz) = crate::places::global(&p);
                let d = ((px - ax).powi(2) + (py - ay).powi(2) + (pz - az).powi(2)).sqrt();
                let round = |x: f64| (x * 1000.0).round() / 1000.0;
                Value::map()
                    .with("at", crate::places::to_value(&p))
                    .with("ground", round(pz))
                    .with("distance", round(d))
            }
        })
    }

    /// An end of a line of sight: an object (by id, or a handle) or a place; `None` for an object
    /// with no place.
    fn sight_end(&self, v: &Value) -> Result<(Option<Position>, Option<ObjectId>), CallError> {
        let f = self.frame("nav.sight")?;
        if let Some(id) = v.as_i64().or_else(|| v.get("id").as_i64()) {
            let id = u32::try_from(id).map_err(|_| bad("an object id is a whole number"))?;
            return Ok((f.places.object(ObjectId(id)), Some(ObjectId(id))));
        }
        crate::places::from_value(v).map(|p| (Some(p), None))
    }

    /// `nav.sight(target [, from])`: whether the straight line is clear; nil where the host cannot
    /// tell, and past the frame's budget.
    pub(crate) fn sight(&mut self, args: &[Value]) -> Result<Value, CallError> {
        self.capability("nav.sight", HostCapability::NavPath)?;
        let (to, _) = match args.first() {
            Some(v) if !v.is_nil() => self.sight_end(v)?,
            _ => return Err(bad("nav.sight looks at an object or a place")),
        };
        let from = match args.get(1) {
            Some(v) if !v.is_nil() => self.sight_end(v)?.0,
            _ => self.frame("nav.sight")?.places.player(),
        };
        let (Some(from), Some(to)) = (from, to) else {
            return Ok(Value::Nil);
        };
        if !self.spend_sight() {
            return Ok(Value::Nil);
        }
        let f = self.frame("nav.sight")?;
        Ok(f.places
            .sight(&raised(&from, SIGHT_HEIGHT), &raised(&to, SIGHT_HEIGHT))
            .map_or(Value::Nil, Value::Bool))
    }

    /// `nav.sights(targets, opts)`: a line of sight to each target, in order.
    pub(crate) fn sights(&mut self, args: &[Value]) -> Result<Value, CallError> {
        self.capability("nav.sights", HostCapability::NavPath)?;
        let targets = args
            .first()
            .and_then(Value::as_list)
            .ok_or_else(|| bad("nav.sights looks at a list of objects or places"))?;
        if targets.len() > TARGETS_PER_CALL {
            return Err(bad(format!(
                "nav.sights looks at most at {TARGETS_PER_CALL} targets a call"
            )));
        }
        let opts = Opts::read(args.get(1))?;
        let (from, from_object) = match &opts.from {
            Some(v) => self.sight_end(v)?,
            None => (self.frame("nav.sights")?.places.player(), None),
        };
        let mut out = Vec::with_capacity(targets.len());
        for target in targets {
            if target.is_nil() {
                return Err(bad("nav.sights looks at objects or places"));
            }
            let (to, to_object) = self.sight_end(target)?;
            let (Some(from), Some(to)) = (from, to) else {
                out.push(Value::map());
                continue;
            };
            if !self.spend_sight() {
                out.push(Value::map().with("busy", true));
                continue;
            }
            #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres from 0 to 0.5
            let ask = SightAsk {
                margin: opts.margin as f32,
                creatures: opts.creatures,
                except: from_object.into_iter().chain(to_object).collect(),
            };
            let f = self.frame("nav.sights")?;
            let seen = f.places.sight_detail(
                &raised(&from, opts.height),
                &raised(&to, opts.target_height),
                &ask,
            );
            out.push(match seen {
                None => Value::map(),
                Some(seen) => {
                    let mut v = Value::map().with("clear", seen.clear);
                    if let Some(at) = seen.at {
                        v = v.with("at", crate::places::to_value(&at));
                    }
                    if let Some(id) = seen.object {
                        v = v.with("object", i64::from(id.0));
                    }
                    v
                }
            });
        }
        Ok(Value::List(out))
    }
}

/// `p` moved by `(dx, dy, dz)` metres: outdoors anywhere in the world, indoors within its landblock
/// (the cell it ends in is found where it is swept).
fn offset(p: &Position, dx: f64, dy: f64, dz: f64) -> Position {
    if crate::places::outdoors(p.cell) {
        let (gx, gy, gz) = crate::places::global(p);
        let unit = crate::places::UNIT;
        let origin = crate::places::ORIGIN;
        if let Some(q) = crate::places::from_coords(
            (gy + dy) / unit - origin,
            (gx + dx) / unit - origin,
            gz + dz,
        ) {
            return q;
        }
    }
    let mut out = *p;
    #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres within a landblock
    {
        out.frame.origin.x += dx as f32;
        out.frame.origin.y += dy as f32;
        out.frame.origin.z += dz as f32;
    }
    out
}
