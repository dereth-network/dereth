//! A plugin's batch of world drawing (`draw.batch`): lines, rings and filled triangles in the 3-D
//! view, handed over whole in one call that replaces the plugin's batch before it. It is for a
//! plugin that draws its own picture of the world and draws it again as it changes (a route and the
//! way to it, how steep the ground about it is), where a marker each would be too many and too slow.
//!
//! A point is a place in the frame of the player's landblock (`{ x, y, z }`, metres, as the player's
//! place gives them), or a cell and an offset, or map coordinates ([`places`]); a triangle's three
//! may be packed as parallel lists ([`places::Points`]). Widths
//! and heights are metres; a colour is `0xAARRGGBB`, its top byte the opacity, or `"#RRGGBB"`
//! (opaque) or `"#AARRGGBB"`. A line is a flat band on the ground between its ends, a ring a flat
//! band round its centre, each with a wall of its `height` over it that fades as it rises; a
//! triangle is filled. The host draws a batch as it draws shapes, against the world's depth or, with
//! `on_top`, over everything ([`Batch::triangles`] gives its triangles).

use dereth_plugin_api::{CallError, Value};
use dereth_primitives::Position;

use crate::places;

/// The most lines one plugin's batch may hold.
pub const MAX_LINES: usize = 512;
/// The most rings.
pub const MAX_RINGS: usize = 256;
/// The most triangles.
pub const MAX_TRIANGLES: usize = 8_192;
/// The segments a ring is drawn with.
const RING_SEGMENTS: u32 = 32;
/// How far a flat band is held over its points, metres: clear of the ground it lies on.
const LIFT: f32 = 0.03;
/// A band's width when the plugin gives none, metres.
const WIDTH: f64 = 0.2;

/// A flat band from one place to another, with a wall of `height` over it.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchLine {
    pub from: Position,
    pub to: Position,
    pub width: f32,
    pub height: f32,
    pub color: u32,
}

/// A flat band round a place, `radius` to its middle, with a wall of `height` over it there.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchRing {
    pub at: Position,
    pub radius: f32,
    pub width: f32,
    pub height: f32,
    pub color: u32,
}

/// A filled triangle.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchTriangle {
    pub points: [Position; 3],
    pub color: u32,
}

/// One plugin's batch.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Batch {
    pub lines: Vec<BatchLine>,
    pub rings: Vec<BatchRing>,
    pub triangles: Vec<BatchTriangle>,
    /// Drawn over whatever stands in front of it.
    pub on_top: bool,
}

fn bad(why: impl Into<String>) -> CallError {
    CallError::BadArgs(why.into())
}

/// A point: in the frame of `frame`'s landblock (`{ x, y, z }`), or a place of either form.
fn point(v: &Value, frame: Option<&Position>) -> Result<Position, CallError> {
    point_of(&|k| v.get(k), frame)
}

/// A point read field by field from `get`: a point's own table, or one of a packed list's.
fn point_of<'a>(
    get: &dyn Fn(&str) -> &'a Value,
    frame: Option<&Position>,
) -> Result<Position, CallError> {
    if !get("cell").is_nil() || !get("ns").is_nil() {
        return places::from_fields(get);
    }
    let n = |k: &str| match get(k) {
        Value::Nil if k == "z" => Ok(0.0),
        x => x.as_f64().filter(|n| n.is_finite()).ok_or_else(|| {
            bad("a point is { x, y, z } in the player's landblock, { cell, x, y, z } or { ns, ew }")
        }),
    };
    let (x, y, z) = (n("x")?, n("y")?, n("z")?);
    let frame = frame
        .ok_or_else(|| bad("a point in the player's landblock needs the player in the world"))?;
    let mut p = *frame;
    #[allow(clippy::cast_possible_truncation)]
    // LINT-OK: metres to a frame's f32 coordinates.
    {
        p.frame.origin = dereth_primitives::Vec3::new(x as f32, y as f32, z as f32);
    }
    p.frame.rotation = dereth_primitives::Quat::IDENTITY;
    Ok(p)
}

/// Metres from `v`'s `key`, `d` when absent, from 0 to 500.
fn metres(v: &Value, key: &str, d: f64) -> Result<f32, CallError> {
    let m = match v.get(key) {
        Value::Nil => d,
        x => x
            .as_f64()
            .filter(|m| m.is_finite() && (0.0..=500.0).contains(m))
            .ok_or_else(|| bad(format!("{key} is a number of metres from 0 to 500")))?,
    };
    #[allow(clippy::cast_possible_truncation)]
    // LINT-OK: metres within 500.
    Ok(m as f32)
}

/// A colour: `0xAARRGGBB`, or `"#RRGGBB"` (opaque) or `"#AARRGGBB"`; opaque white when absent.
fn color(v: &Value) -> Result<u32, CallError> {
    match v.get("color") {
        Value::Nil => Ok(0xFFFF_FFFF),
        Value::Str(s) => {
            let hex = s.strip_prefix('#').unwrap_or_default();
            let n = u32::from_str_radix(hex, 16)
                .ok()
                .filter(|_| matches!(hex.len(), 6 | 8));
            match (n, hex.len()) {
                (Some(n), 6) => Ok(0xFF00_0000 | n),
                (Some(n), _) => Ok(n),
                _ => Err(bad(format!(
                    "{s:?} is not a colour (\"#RRGGBB\" or \"#AARRGGBB\")"
                ))),
            }
        }
        x => x
            .as_i64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| bad("a colour is 0xAARRGGBB, \"#RRGGBB\" or \"#AARRGGBB\"")),
    }
}

/// The list `key` of `v`, at most `max` long.
fn list<'a>(v: &'a Value, key: &str, max: usize) -> Result<&'a [Value], CallError> {
    let items = match v.get(key) {
        Value::Nil => return Ok(&[]),
        x => x.as_list().ok_or_else(|| bad(format!("{key} is a list")))?,
    };
    if items.len() > max {
        return Err(bad(format!("a batch holds at most {max} {key}")));
    }
    Ok(items)
}

impl Batch {
    /// Read a plugin's batch; `frame` is the player's place, the frame of a point given as
    /// `{ x, y, z }`. `None` for nil or a batch with nothing in it: the plugin draws nothing.
    ///
    /// # Errors
    /// A field of the wrong kind, a point the host cannot place, or more than a batch may hold.
    pub fn from_value(v: &Value, frame: Option<&Position>) -> Result<Option<Self>, CallError> {
        if v.is_nil() {
            return Ok(None);
        }
        if v.as_map().is_none() {
            return Err(bad("a batch is a table of lines, rings and triangles"));
        }
        for (k, _) in v.as_map().into_iter().flatten() {
            if !matches!(k.as_str(), "lines" | "rings" | "triangles" | "on_top") {
                return Err(bad(format!("a batch has no field {k:?}")));
            }
        }
        let lines = list(v, "lines", MAX_LINES)?
            .iter()
            .map(|l| {
                Ok(BatchLine {
                    from: point(l.get("from"), frame)?,
                    to: point(l.get("to"), frame)?,
                    width: metres(l, "width", WIDTH)?,
                    height: metres(l, "height", 0.0)?,
                    color: color(l)?,
                })
            })
            .collect::<Result<Vec<_>, CallError>>()?;
        let rings = list(v, "rings", MAX_RINGS)?
            .iter()
            .map(|r| {
                Ok(BatchRing {
                    at: point(r.get("at"), frame)?,
                    radius: metres(r, "radius", 1.0)?,
                    width: metres(r, "width", WIDTH)?,
                    height: metres(r, "height", 0.0)?,
                    color: color(r)?,
                })
            })
            .collect::<Result<Vec<_>, CallError>>()?;
        let triangles = list(v, "triangles", MAX_TRIANGLES)?
            .iter()
            .map(|t| {
                let p = places::Points::of(t.get("points"), true)
                    .transpose()?
                    .filter(|p| p.len() == 3)
                    .ok_or_else(|| bad("a triangle's points are a list of three"))?;
                let corner = |i: usize| point_of(&|k| p.field(i, k), frame);
                Ok(BatchTriangle {
                    points: [corner(0)?, corner(1)?, corner(2)?],
                    color: color(t)?,
                })
            })
            .collect::<Result<Vec<_>, CallError>>()?;
        let on_top = match v.get("on_top") {
            Value::Nil => false,
            b => b.as_bool().ok_or_else(|| bad("on_top is true or false"))?,
        };
        if lines.is_empty() && rings.is_empty() && triangles.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            lines,
            rings,
            triangles,
            on_top,
        }))
    }

    /// The batch as filled triangles, each corner a point of the world as `to_render` places it
    /// (metres, Z up) with its colour (`0xAARRGGBB`), three a triangle. What `to_render` cannot
    /// place is left out.
    #[must_use]
    pub fn triangles(
        &self,
        to_render: &dyn Fn(&Position) -> Option<[f32; 3]>,
    ) -> Vec<([f32; 3], u32)> {
        let mut out = Vec::new();
        for l in &self.lines {
            if let (Some(a), Some(b)) = (to_render(&l.from), to_render(&l.to)) {
                line(&mut out, a, b, l.width, l.height, l.color);
            }
        }
        for r in &self.rings {
            if let Some(c) = to_render(&r.at) {
                ring(&mut out, c, r.radius, r.width, r.height, r.color);
            }
        }
        for t in &self.triangles {
            if let [Some(a), Some(b), Some(c)] = t.points.each_ref().map(to_render) {
                out.extend([(a, t.color), (b, t.color), (c, t.color)]);
            }
        }
        out
    }

    /// What the conformance driver lists of a batch.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "lines={} rings={} triangles={}{}",
            self.lines.len(),
            self.rings.len(),
            self.triangles.len(),
            if self.on_top { " on_top" } else { "" }
        )
    }
}

/// A wall's top: its colour a sixteenth as opaque.
fn faded(color: u32) -> u32 {
    (color & 0x00FF_FFFF) | (((color >> 24) / 16) << 24)
}

fn quad(out: &mut Vec<([f32; 3], u32)>, c: [[f32; 3]; 4], col: [u32; 4]) {
    out.extend([(c[0], col[0]), (c[1], col[1]), (c[2], col[2])]);
    out.extend([(c[2], col[2]), (c[1], col[1]), (c[3], col[3])]);
}

fn up(p: [f32; 3], by: f32) -> [f32; 3] {
    [p[0], p[1], p[2] + by]
}

fn line(
    out: &mut Vec<([f32; 3], u32)>,
    a: [f32; 3],
    b: [f32; 3],
    width: f32,
    height: f32,
    color: u32,
) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        return;
    }
    let (px, py) = (-dy / len * width / 2.0, dx / len * width / 2.0);
    let side = |p: [f32; 3], s: f32| [p[0] + s * px, p[1] + s * py, p[2] + LIFT];
    quad(
        out,
        [side(a, -1.0), side(a, 1.0), side(b, -1.0), side(b, 1.0)],
        [color; 4],
    );
    if height > 0.0 {
        let top = faded(color);
        quad(
            out,
            [a, up(a, height), b, up(b, height)],
            [color, top, color, top],
        );
    }
}

fn ring(
    out: &mut Vec<([f32; 3], u32)>,
    c: [f32; 3],
    radius: f32,
    width: f32,
    height: f32,
    color: u32,
) {
    let (inner, outer) = ((radius - width / 2.0).max(0.0), radius + width / 2.0);
    let at = |r: f32, i: u32, z: f32| {
        #[allow(clippy::cast_precision_loss)] // within 32
        let a = i as f32 / RING_SEGMENTS as f32 * std::f32::consts::TAU;
        let (s, k) = (
            dereth_primitives::num::math::sinf(a),
            dereth_primitives::num::math::cosf(a),
        );
        [c[0] + r * k, c[1] + r * s, c[2] + z]
    };
    let top = faded(color);
    for i in 0..RING_SEGMENTS {
        let j = i + 1;
        quad(
            out,
            [
                at(inner, i, LIFT),
                at(outer, i, LIFT),
                at(inner, j, LIFT),
                at(outer, j, LIFT),
            ],
            [color; 4],
        );
        if height > 0.0 {
            quad(
                out,
                [
                    at(radius, i, 0.0),
                    at(radius, i, height),
                    at(radius, j, 0.0),
                    at(radius, j, height),
                ],
                [color, top, color, top],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (a batch's reading and its triangles as data; the conformance case pins what
    //! a host does with it).

    use super::{Batch, MAX_TRIANGLES};
    use dereth_plugin_api::Value;
    use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};

    fn me() -> Position {
        Position::new(
            CellId(0xA9B4_0021),
            Frame::new(Vec3::new(90.0, 100.0, 12.0), Quat::IDENTITY),
        )
    }

    fn at(x: f64, y: f64, z: f64) -> Value {
        Value::map().with("x", x).with("y", y).with("z", z)
    }

    /// The landblock's own frame, Z up, as a renderer with the player's block at the origin has it.
    fn local(p: &Position) -> Option<[f32; 3]> {
        Some([p.frame.origin.x, p.frame.origin.y, p.frame.origin.z])
    }

    #[test]
    fn a_batch_reads_points_in_the_players_landblock_widths_in_metres_and_argb_colours() {
        let v = Value::map()
            .with(
                "lines",
                vec![Value::map()
                    .with("from", at(10.0, 10.0, 0.0))
                    .with("to", at(20.0, 10.0, 0.0))
                    .with("width", 0.5)
                    .with("color", 0x8000_FF00_i64)],
            )
            .with(
                "rings",
                vec![Value::map()
                    .with("at", at(5.0, 5.0, 1.0))
                    .with("radius", 3.0)
                    .with("height", 2.0)
                    .with("color", "#FF0000")],
            )
            .with(
                "triangles",
                vec![Value::map()
                    .with(
                        "points",
                        vec![at(0.0, 0.0, 0.0), at(1.0, 0.0, 0.0), at(0.0, 1.0, 0.0)],
                    )
                    .with("color", "#40FFFFFF")],
            );
        let b = Batch::from_value(&v, Some(&me()))
            .expect("read")
            .expect("something to draw");
        assert_eq!(b.lines[0].from.cell, CellId(0xA9B4_0021));
        assert_eq!(b.lines[0].to.frame.origin, Vec3::new(20.0, 10.0, 0.0));
        assert_eq!((b.lines[0].width, b.lines[0].color), (0.5, 0x8000_FF00));
        assert_eq!(
            (b.rings[0].radius, b.rings[0].height, b.rings[0].color),
            (3.0, 2.0, 0xFFFF_0000)
        );
        assert_eq!(b.triangles[0].color, 0x40FF_FFFF);
        assert_eq!(b.summary(), "lines=1 rings=1 triangles=1");

        // A line is a flat band of its width a little over its ends; a ring a band of 32 segments and
        // its wall, fading as it rises; a triangle as given.
        let t = b.triangles(&local);
        assert_eq!(t.len(), 6 + 32 * 12 + 3);
        let band: Vec<[f32; 3]> = t[..6].iter().map(|(p, _)| *p).collect();
        assert!(band
            .iter()
            .all(|p| (p[2] - 0.03).abs() < 1e-6 && (p[1] - 10.0).abs() <= 0.25 + 1e-6));
        assert!(
            band.iter().any(|p| (p[1] - 9.75).abs() < 1e-6)
                && band.iter().any(|p| (p[1] - 10.25).abs() < 1e-6)
        );
        let wall_top = t[6..6 + 12]
            .iter()
            .find(|(p, _)| (p[2] - 3.0).abs() < 1e-6)
            .expect("the wall's top");
        assert_eq!(wall_top.1, 0x0FFF_0000);
        assert_eq!(t[t.len() - 1], ([0.0, 1.0, 0.0], 0x40FF_FFFF));
    }

    #[test]
    fn nil_or_an_empty_batch_draws_nothing_and_a_wrong_one_is_refused() {
        let me = me();
        assert_eq!(Batch::from_value(&Value::Nil, Some(&me)), Ok(None));
        assert_eq!(
            Batch::from_value(&Value::map().with("lines", Vec::<Value>::new()), Some(&me)),
            Ok(None)
        );
        let refused = |v: Value, frame| Batch::from_value(&v, frame).expect_err("refused");
        refused(Value::map().with("circles", Vec::<Value>::new()), Some(&me));
        refused(
            Value::map().with("lines", vec![Value::map().with("from", at(0.0, 0.0, 0.0))]),
            Some(&me),
        );
        refused(
            Value::map().with(
                "rings",
                vec![Value::map()
                    .with("at", at(0.0, 0.0, 0.0))
                    .with("color", "red")],
            ),
            Some(&me),
        );
        // A point in the player's landblock with no player to place it by.
        refused(
            Value::map().with("rings", vec![Value::map().with("at", at(0.0, 0.0, 0.0))]),
            None,
        );
        let many = vec![
            Value::map().with(
                "points",
                vec![at(0.0, 0.0, 0.0), at(1.0, 0.0, 0.0), at(0.0, 1.0, 0.0)]
            );
            MAX_TRIANGLES + 1
        ];
        refused(Value::map().with("triangles", many), Some(&me));
        // A point of either place form needs no player.
        let cell = Value::map()
            .with("cell", 0xA9B4_0021_i64)
            .with("x", 1.0)
            .with("y", 2.0)
            .with("z", 0.0);
        let b = Batch::from_value(
            &Value::map()
                .with("rings", vec![Value::map().with("at", cell)])
                .with("on_top", true),
            None,
        )
        .expect("read")
        .expect("a ring");
        assert!(b.on_top && b.summary().ends_with("on_top"));
    }

    #[test]
    fn a_triangles_points_may_be_packed_in_any_form_a_point_takes() {
        let nums = |n: [f64; 3]| Value::List(n.iter().map(|&x| Value::from(x)).collect());
        let triangle = |points: Value| {
            let v = Value::map().with("triangles", vec![Value::map().with("points", points)]);
            Batch::from_value(&v, Some(&me())).map(|b| b.expect("a triangle").triangles[0].clone())
        };
        let plain = triangle(Value::List(vec![
            at(0.0, 0.0, 0.0),
            at(1.0, 0.0, 0.5),
            at(0.0, 1.0, 0.0),
        ]));
        let packed = triangle(
            Value::map()
                .with("x", nums([0.0, 1.0, 0.0]))
                .with("y", nums([0.0, 0.0, 1.0]))
                .with("z", nums([0.0, 0.5, 0.0])),
        );
        assert_eq!(packed, plain);
        assert!(triangle(
            Value::map()
                .with("ns", nums([42.2, 42.21, 42.2]))
                .with("ew", nums([33.8, 33.8, 33.81]))
        )
        .is_ok());
        assert!(
            triangle(
                Value::map()
                    .with("x", nums([0.0, 1.0, 0.0]))
                    .with("y", Value::List(vec![Value::from(0.0); 2]))
            )
            .is_err(),
            "lists of different lengths"
        );
    }
}
