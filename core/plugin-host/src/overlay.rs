//! Overlays: what a plugin marks in the world rather than in a window.
//!
//! A plugin adds **markers**: a marker on an object or a place in the world (`overlay.world`), a
//! blip on the radar (`overlay.radar`), points or a line on the map (`overlay.map`), and one
//! direction arrow toward an object or a place (`overlay.arrow`); and, in the world as well,
//! **shapes** (a line between two objects or places, a ring or a square on the ground, text
//! floating at a height) and the **nametags** layer (a label over every object of the kinds a
//! plugin names, within a range). Markers are data: the host keeps
//! them per plugin, resolves where each one is every frame ([`Overlays`]), and each client draws
//! them its own way (the 3-D client in the scene and on its radar and map; a host with no display
//! lists them). A plugin's markers go when it unloads, and a marker with `expires` (seconds) goes when its
//! time is up.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use dereth_client_runtime::frame_hook::Places;
use dereth_plugin_api::{CallError, HostCapability, Value};
use dereth_primitives::{ObjectId, Position};

use dereth_client_contract::overlay::{PathLook, PathStyle};

use crate::places;

/// The most markers one plugin may keep.
pub const MAX_MARKERS: usize = 256;
/// The most paths (`draw.path`) one plugin keeps at a time, among its markers.
pub const MAX_PATHS: usize = 16;
/// The most points one map marker may hold.
pub const MAX_POINTS: usize = 4_096;

/// Where a marker is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    World,
    Radar,
    Map,
    Arrow,
    /// A line, a ring, a square or floating text in the 3-D view.
    Shape,
    /// The nametags layer; one per plugin. Resolved into one [`Kind::Nametag`] per object.
    Nametags,
    /// One object's nametag, as the layer resolved it.
    Nametag,
}

impl Kind {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::World => "world",
            Self::Radar => "radar",
            Self::Map => "map",
            Self::Arrow => "arrow",
            Self::Shape => "shape",
            Self::Nametags => "nametags",
            Self::Nametag => "nametag",
        }
    }

    /// A kind a plugin adds by name (a nametag is only ever resolved from the layer).
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::World,
            Self::Radar,
            Self::Map,
            Self::Arrow,
            Self::Shape,
            Self::Nametags,
        ]
        .into_iter()
        .find(|k| k.name() == s)
    }

    /// The host capability that draws it.
    #[must_use]
    pub const fn capability(self) -> HostCapability {
        match self {
            Self::World | Self::Shape | Self::Nametags | Self::Nametag => {
                HostCapability::OverlayWorld
            }
            Self::Radar => HostCapability::OverlayRadar,
            Self::Map => HostCapability::OverlayMap,
            Self::Arrow => HostCapability::OverlayArrow,
        }
    }

    /// The colour a marker of this kind has when the plugin names none (`0xRRGGBB`).
    const fn default_color(self) -> u32 {
        match self {
            Self::World | Self::Arrow | Self::Shape => 0xFF_D7_00,
            Self::Radar => 0x00_FF_FF,
            Self::Map => 0xFF_40_40,
            Self::Nametags | Self::Nametag => 0xFF_FF_FF,
        }
    }
}

/// What a marker is attached to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    Object(ObjectId),
    Place(Position),
}

/// What a shape is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    /// From its anchor to `to`.
    Line,
    /// A circle of `radius` metres about its anchor, flat at its height.
    Ring,
    /// A square `radius` metres from its anchor to each side, flat at its height.
    Square,
    /// Its label, floating at its height.
    Text,
    /// A path through its points, drawn in the world in its style: kept by the host, which starts
    /// it at the character, holds it over the ground and moves it as time passes.
    Path,
    /// A journey's way ahead, from the character on through its path's places, a short step
    /// apart. The host draws a shown journey with it; it is not a shape a plugin names.
    Trail,
    /// Where a journey ends, at its anchor. The host draws a shown journey's end with it; it is
    /// not a shape a plugin names.
    Goal,
}

impl ShapeKind {
    /// Every shape, as a plugin names it.
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Line, "line"),
        (Self::Ring, "ring"),
        (Self::Square, "square"),
        (Self::Text, "text"),
        (Self::Path, "path"),
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Trail => "trail",
            Self::Goal => "goal",
            _ => Self::ALL
                .iter()
                .find(|(s, _)| *s == self)
                .map_or("", |(_, n)| n),
        }
    }
}

/// What the nametags layer labels: the kinds of object, how far, how many at most (the nearest),
/// and whether a label shows health.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Nametags {
    pub players: bool,
    pub monsters: bool,
    pub npcs: bool,
    pub portals: bool,
    pub within: f64,
    pub limit: usize,
    pub health: bool,
}

/// How far a nametags layer reaches when a plugin does not say, and the farthest it may.
pub const NAMETAGS_WITHIN: f64 = 35.0;
pub const NAMETAGS_WITHIN_MAX: f64 = 250.0;
/// How many tags a nametags layer shows when a plugin does not say, and the most it may.
pub const NAMETAGS_LIMIT: usize = 20;
pub const NAMETAGS_LIMIT_MAX: usize = 100;
/// Over how many metres at the far end of its range a nametag fades out (half the range, for a
/// range shorter than twice this).
pub const NAMETAGS_FADE: f64 = 10.0;

/// How strongly a nametag `distance` metres away is drawn in a layer reaching `within`: whole
/// until the last [`NAMETAGS_FADE`] metres of the range, then fading evenly to nothing at its end.
#[must_use]
pub fn nametag_strength(distance: f64, within: f64) -> f64 {
    let fade = NAMETAGS_FADE.min(within / 2.0);
    if fade <= 0.0 {
        return 1.0;
    }
    ((within - distance) / fade).clamp(0.0, 1.0)
}

/// One marker, as a plugin declared it.
#[derive(Debug, Clone, PartialEq)]
pub struct Marker {
    pub kind: Kind,
    /// What it marks (a world marker, a blip, the arrow); `None` for a map marker of points.
    pub anchor: Option<Anchor>,
    /// A map marker's points, in order.
    pub points: Vec<Position>,
    /// Whether a map marker's points are joined into a line.
    pub line: bool,
    pub label: String,
    /// `0xRRGGBB`.
    pub color: u32,
    /// An icon from the game's data, by id.
    pub icon: Option<u32>,
    /// When it goes, on the frame clock.
    pub until: Option<f64>,
    /// A shape's kind.
    pub shape: Option<ShapeKind>,
    /// A line's other end.
    pub to: Option<Anchor>,
    /// A ring's radius, or a square's half side, in metres.
    pub radius: f64,
    /// How high above its anchor a shape is drawn, in metres.
    pub height: f64,
    /// A shape's line width in pixels, 1 to 6.
    pub width: i32,
    /// The nametags layer's settings.
    pub nametags: Option<Nametags>,
    /// Drawn over the world even where something stands in front of it.
    pub on_top: bool,
    /// A path's style.
    pub style: Option<PathStyle>,
}

fn bad(msg: impl Into<String>) -> CallError {
    CallError::BadArgs(msg.into())
}

/// A colour a plugin named: `"#RRGGBB"` or a number `0xRRGGBB`.
fn color(v: &Value, kind: Kind) -> Result<u32, CallError> {
    match v {
        Value::Nil => Ok(kind.default_color()),
        Value::Str(s) => s
            .strip_prefix('#')
            .filter(|h| h.len() == 6)
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .ok_or_else(|| bad(format!("{s:?} is not a colour (\"#RRGGBB\")"))),
        other => other
            .as_i64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n <= 0xFF_FF_FF)
            .ok_or_else(|| bad("a colour is \"#RRGGBB\" or a number 0xRRGGBB")),
    }
}

impl Marker {
    /// Read a marker of `kind` from a plugin's table.
    ///
    /// # Errors
    /// A field of the wrong kind, a marker with nothing to mark, or too many points.
    pub fn from_value(kind: Kind, v: &Value, now: f64) -> Result<Self, CallError> {
        for k in v.as_map().into_iter().flatten().map(|(k, _)| k) {
            let known: &[&str] = match kind {
                Kind::Map => &["points", "line", "label", "color", "expires"],
                Kind::Shape => &[
                    "shape",
                    "object",
                    "position",
                    "to_object",
                    "to_position",
                    "radius",
                    "height",
                    "width",
                    "label",
                    "color",
                    "expires",
                    "on_top",
                    "points",
                    "look",
                    "image",
                    "glow",
                    "fade",
                    "drift",
                    "reach",
                    "from_player",
                ],
                Kind::Nametags => &[
                    "players", "monsters", "npcs", "portals", "within", "limit", "health", "color",
                    "on_top",
                ],
                Kind::World => &[
                    "object", "position", "label", "color", "icon", "expires", "on_top",
                ],
                _ => &["object", "position", "label", "color", "icon", "expires"],
            };
            if !known.contains(&k.as_str()) {
                return Err(bad(format!("a {} marker has no field {k:?}", kind.name())));
            }
        }
        let anchor = match (v.get("object"), v.get("position")) {
            (Value::Nil, Value::Nil) => None,
            (o, Value::Nil) => Some(Anchor::Object(
                o.as_i64()
                    .and_then(|i| u32::try_from(i).ok())
                    .map(ObjectId)
                    .ok_or_else(|| bad("a marker's object must be an object id"))?,
            )),
            (Value::Nil, p) => Some(Anchor::Place(places::from_value(p)?)),
            _ => return Err(bad("a marker marks an object or a position, not both")),
        };
        let points = match v.get("points") {
            Value::Nil => Vec::new(),
            p => {
                let list = places::Points::of(p, false)
                    .ok_or_else(|| bad("a map marker's points must be a list of places"))??;
                if list.len() > MAX_POINTS {
                    return Err(bad(format!(
                        "a map marker holds at most {MAX_POINTS} points"
                    )));
                }
                list.places()?
            }
        };
        let to = match (v.get("to_object"), v.get("to_position")) {
            (Value::Nil, Value::Nil) => None,
            (o, Value::Nil) => Some(Anchor::Object(
                o.as_i64()
                    .and_then(|i| u32::try_from(i).ok())
                    .map(ObjectId)
                    .ok_or_else(|| bad("a line's to_object must be an object id"))?,
            )),
            (Value::Nil, p) => Some(Anchor::Place(places::from_value(p)?)),
            _ => return Err(bad("a line ends at an object or a position, not both")),
        };
        let shape = match (kind, v.get("shape").as_str()) {
            (Kind::Shape, Some(s)) => Some(
                ShapeKind::ALL
                    .iter()
                    .find(|(_, n)| *n == s)
                    .map(|(k, _)| *k)
                    .ok_or_else(|| bad("a shape is line, ring, square, text or path"))?,
            ),
            (Kind::Shape, None) => return Err(bad("a shape names its shape")),
            _ => None,
        };
        let metres = |k: &str, d: f64| match v.get(k) {
            Value::Nil => Ok(d),
            x => x
                .as_f64()
                .filter(|m| m.is_finite() && (0.0..=500.0).contains(m))
                .ok_or_else(|| bad(format!("{k} is a number of metres from 0 to 500"))),
        };
        let radius = metres("radius", 1.0)?;
        let height = metres(
            "height",
            if shape == Some(ShapeKind::Text) {
                2.0
            } else {
                0.1
            },
        )?;
        if shape == Some(ShapeKind::Line) && to.is_none() {
            return Err(bad("a line needs to_object or to_position"));
        }
        let path = shape == Some(ShapeKind::Path);
        if path && points.len() < 2 {
            return Err(bad("a path needs two or more points"));
        }
        let style = if path { Some(path_style(v)?) } else { None };
        let nametags = (kind == Kind::Nametags).then(|| Nametags {
            players: v.get("players").as_bool().unwrap_or(false),
            monsters: v.get("monsters").as_bool().unwrap_or(false),
            npcs: v.get("npcs").as_bool().unwrap_or(false),
            portals: v.get("portals").as_bool().unwrap_or(false),
            within: v
                .get("within")
                .as_f64()
                .unwrap_or(NAMETAGS_WITHIN)
                .clamp(1.0, NAMETAGS_WITHIN_MAX),
            limit: v
                .get("limit")
                .as_i64()
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(NAMETAGS_LIMIT)
                .clamp(1, NAMETAGS_LIMIT_MAX),
            health: v.get("health").as_bool().unwrap_or(false),
        });
        match kind {
            Kind::Map if points.is_empty() => return Err(bad("a map marker needs points")),
            Kind::World | Kind::Radar | Kind::Arrow | Kind::Shape if anchor.is_none() && !path => {
                return Err(bad(format!(
                    "a {} marker needs an object or a position",
                    kind.name()
                )))
            }
            _ => {}
        }
        let until = match v.get("expires") {
            Value::Nil => None,
            u => Some(
                now + u
                    .as_f64()
                    .filter(|s| s.is_finite() && *s >= 0.0)
                    .ok_or_else(|| bad("expires is a number of seconds"))?,
            ),
        };
        Ok(Self {
            kind,
            anchor,
            points,
            line: v.get("line").as_bool().unwrap_or(false),
            label: v.get("label").as_str().unwrap_or_default().to_owned(),
            color: color(v.get("color"), kind)?,
            icon: v.get("icon").as_i64().and_then(|i| u32::try_from(i).ok()),
            until,
            shape,
            to,
            radius,
            height,
            width: v
                .get("width")
                .as_i64()
                .and_then(|w| i32::try_from(w).ok())
                .unwrap_or(2)
                .clamp(1, 6),
            nametags,
            on_top: match v.get("on_top") {
                Value::Nil => false,
                b => b.as_bool().ok_or_else(|| bad("on_top is true or false"))?,
            },
            style,
        })
    }
}

/// A path's style from a plugin's table, each measure defaulting by its look: a glow at the
/// middle of the body, in its picture's own colours, moving along at 0.8 m/s and fading over 24
/// metres; a ribbon, dashes or a picture on the
/// ground in the marker blue, the dashes and the picture moving along it.
///
/// # Errors
/// A look not known, a picture look with no picture, or a measure out of its range.
fn path_style(v: &Value) -> Result<PathStyle, CallError> {
    let look = match (v.get("look"), v.get("image")) {
        (Value::Nil, Value::Nil) => PathLook::Glow,
        (Value::Nil, i) => PathLook::Image(
            i.as_str()
                .ok_or_else(|| bad("a path's image is the name of one of the plugin's pictures"))?
                .to_owned(),
        ),
        (l, i) => match (l.as_str(), i) {
            (Some("glow"), Value::Nil) => PathLook::Glow,
            (Some("ribbon"), Value::Nil) => PathLook::Ribbon,
            (Some("dashes"), Value::Nil) => PathLook::Dashes,
            (Some("image"), Value::Str(name)) => PathLook::Image(name.clone()),
            (Some("image"), _) => return Err(bad("an image path names its image")),
            (Some("glow" | "ribbon" | "dashes"), _) => {
                return Err(bad("only an image path has an image"))
            }
            _ => return Err(bad("a path's look is glow, ribbon, dashes or image")),
        },
    };
    let glow = look == PathLook::Glow;
    let number = |k: &str, d: f64, lo: f64, hi: f64| -> Result<f32, CallError> {
        let n = match v.get(k) {
            Value::Nil => d,
            x => x
                .as_f64()
                .filter(|n| n.is_finite() && (lo..=hi).contains(n))
                .ok_or_else(|| bad(format!("a path's {k} is a number from {lo} to {hi}")))?,
        };
        #[allow(clippy::cast_possible_truncation)] // LINT-OK: a measure within its range
        Ok(n as f32)
    };
    let width = number(
        "width",
        match look {
            PathLook::Glow => 0.48,
            PathLook::Ribbon => 0.4,
            PathLook::Dashes => 0.3,
            PathLook::Image(_) => 0.5,
        },
        0.02,
        5.0,
    )?;
    let height = match v.get("height") {
        Value::Nil if glow => None,
        Value::Nil => Some(0.05),
        _ => Some(number("height", 0.0, 0.0, 20.0)?),
    };
    // A glow is drawn in its picture's own colours: white leaves them as they are.
    let color = match v.get("color") {
        Value::Nil if glow => 0xFF_FF_FF,
        c => color(c, Kind::Shape)?,
    };
    Ok(PathStyle {
        width,
        height,
        color,
        glow: number("glow", if glow { 0.9 } else { 0.85 }, 0.0, 1.0)?,
        fade: number("fade", if glow { 24.0 } else { 30.0 }, 0.0, 500.0)?,
        drift: number(
            "drift",
            match look {
                PathLook::Dashes => 1.2,
                PathLook::Image(_) => 1.0,
                PathLook::Glow => 0.8,
                PathLook::Ribbon => 0.0,
            },
            -20.0,
            20.0,
        )?,
        reach: number("reach", 30.0, 1.0, 200.0)?,
        from_player: match v.get("from_player") {
            Value::Nil => true,
            b => b
                .as_bool()
                .ok_or_else(|| bad("from_player is true or false"))?,
        },
        look,
    })
}

/// The points around a ring, and the corners of a square, in order and closed.
const RING_POINTS: usize = 32;

/// One marker, resolved for drawing this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayView {
    pub plugin: String,
    pub id: i64,
    pub kind: Kind,
    pub label: String,
    pub color: u32,
    pub icon: Option<u32>,
    /// The object it marks, if it marks one.
    pub object: Option<ObjectId>,
    /// Where it is this frame (`None` when its object is out of sight).
    pub at: Option<Position>,
    pub points: Vec<Position>,
    pub line: bool,
    /// A shape's kind.
    pub shape: Option<ShapeKind>,
    /// A shape's outline in the world this frame, in order (a line's two ends, a ring's points
    /// closed); empty for text and when what it is anchored to is out of sight.
    pub path: Vec<Position>,
    /// A shape's line width in pixels.
    pub width: i32,
    /// Drawn over the world even where something stands in front of it.
    pub on_top: bool,
    /// A nametag's layer's range, in metres, over the end of which it fades.
    pub reach: Option<f64>,
    /// A path's style.
    pub style: Option<PathStyle>,
    /// A path drawn from the character: how far along its own points the character is, metres
    /// (0 for any other).
    pub along: f32,
}

/// `p` moved by `dx`, `dy`, `dz` metres in its own cell's frame.
fn moved(p: &Position, dx: f64, dy: f64, dz: f64) -> Position {
    let mut q = *p;
    #[allow(clippy::cast_possible_truncation)]
    // LINT-OK: metres to a frame's f32 coordinates.
    {
        q.frame.origin.x += dx as f32;
        q.frame.origin.y += dy as f32;
        q.frame.origin.z += dz as f32;
    }
    q
}

/// A shape's outline: a line's two ends, a ring's points or a square's corners, closed.
fn outline(m: &Marker, at: &Position, to: Option<&Position>) -> Vec<Position> {
    let base = moved(at, 0.0, 0.0, m.height);
    match m.shape {
        Some(ShapeKind::Line) => to
            .map(|t| vec![base, moved(t, 0.0, 0.0, m.height)])
            .unwrap_or_default(),
        Some(ShapeKind::Ring) => (0..=RING_POINTS)
            .map(|i| {
                let a = f64::from(u32::try_from(i).unwrap_or(0)) / 32.0 * std::f64::consts::TAU;
                moved(
                    &base,
                    m.radius * dereth_primitives::num::math::cos(a),
                    m.radius * dereth_primitives::num::math::sin(a),
                    0.0,
                )
            })
            .collect(),
        Some(ShapeKind::Square) => {
            let r = m.radius;
            [(-r, -r), (r, -r), (r, r), (-r, r), (-r, -r)]
                .iter()
                .map(|(dx, dy)| moved(&base, *dx, *dy, 0.0))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Every plugin's markers as they stand this frame, with the player's position (an arrow points
/// from it; a renderer turns that into a direction on screen).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlays {
    pub player: Option<Position>,
    pub markers: Vec<OverlayView>,
    /// The frame's time, seconds, for what a renderer moves as time passes (a journey's trail).
    pub time: f64,
}

impl Overlays {
    /// Resolve every plugin's markers against this frame's places.
    #[must_use]
    pub fn resolve<'a>(
        places: &dyn Places,
        world: &dereth_client_model::World,
        markers: impl Iterator<Item = (&'a str, &'a BTreeMap<i64, Marker>)>,
    ) -> Self {
        let mut out = Self {
            player: places.player(),
            markers: Vec::new(),
            time: 0.0,
        };
        // Nothing marks one the player chose not to see.
        let hidden = world.hidden_by_choice();
        for (plugin, ms) in markers {
            for (&id, m) in ms {
                if m.kind == Kind::Nametags {
                    continue;
                }
                let place = |a: Option<Anchor>| match a {
                    Some(Anchor::Object(o)) if Some(o) == world.player => places.player(),
                    Some(Anchor::Object(o)) if hidden.contains(o) => None,
                    Some(Anchor::Object(o)) => places.object(o),
                    Some(Anchor::Place(p)) => Some(p),
                    None => None,
                };
                let object = match m.anchor {
                    Some(Anchor::Object(o)) => Some(o),
                    _ => None,
                };
                let at = place(m.anchor);
                let path = match (m.kind, &at, &m.style) {
                    (Kind::Shape, _, Some(style)) => crate::trail::path_ahead(
                        style
                            .from_player
                            .then(|| places.player())
                            .flatten()
                            .as_ref(),
                        &m.points,
                        style.reach,
                    ),
                    (Kind::Shape, Some(a), None) => outline(m, a, place(m.to).as_ref()),
                    _ => Vec::new(),
                };
                let at = if m.style.is_some() {
                    path.first().copied()
                } else {
                    at
                };
                let at = if m.shape == Some(ShapeKind::Text) {
                    at.map(|a| moved(&a, 0.0, 0.0, m.height))
                } else {
                    at
                };
                out.markers.push(OverlayView {
                    plugin: plugin.to_owned(),
                    id,
                    kind: m.kind,
                    label: m.label.clone(),
                    color: m.style.as_ref().map_or(m.color, |s| s.color),
                    icon: m.icon,
                    object,
                    at,
                    // A path's own points are the plugin's; what is drawn is its path.
                    points: if m.style.is_some() {
                        Vec::new()
                    } else {
                        m.points.clone()
                    },
                    line: m.line,
                    shape: m.shape,
                    path,
                    width: m.width,
                    on_top: m.on_top,
                    reach: None,
                    along: match (&m.style, places.player()) {
                        (Some(s), Some(me)) if s.from_player => {
                            crate::trail::path_along(&me, &m.points)
                        }
                        _ => 0.0,
                    },
                    style: m.style.clone(),
                });
            }
        }
        out
    }

    /// The arrow's direction relative to the player's heading, in degrees (0 straight ahead,
    /// clockwise), and its distance in metres.
    #[must_use]
    pub fn arrow_of(&self, view: &OverlayView) -> Option<(f64, f64)> {
        let (me, at) = (self.player.as_ref()?, view.at.as_ref()?);
        let rel = places::turn(places::heading(me), places::bearing(me, at));
        Some((rel, places::distance(me, at)))
    }

    /// The markers as text, one a line: what a host with no display shows, and what a test
    /// compares.
    #[must_use]
    pub fn dump(&self) -> String {
        let mut out = String::new();
        for v in &self.markers {
            let _ = write!(out, "{} {} #{}", v.kind.name(), v.plugin, v.id);
            if !v.label.is_empty() {
                let _ = write!(out, " label={:?}", v.label);
            }
            let _ = write!(out, " color=#{:06X}", v.color);
            if let Some(o) = v.object {
                let _ = write!(out, " object=0x{:08X}", o.0);
            }
            let at = |p: &Position| match places::coords(p) {
                Some((ns, ew)) => format!("{ns:.2}N {ew:.2}E"),
                None => format!(
                    "0x{:08X} {:.1} {:.1} {:.1}",
                    p.cell.0, p.frame.origin.x, p.frame.origin.y, p.frame.origin.z
                ),
            };
            match &v.at {
                Some(p) => {
                    let _ = write!(out, " at={}", at(p));
                }
                None if v.kind != Kind::Map => out.push_str(" at=unseen"),
                None => {}
            }
            if v.kind == Kind::Arrow {
                if let Some((rel, d)) = self.arrow_of(v) {
                    let _ = write!(out, " turn={rel:.0} distance={d:.1}");
                }
            }
            if let Some(s) = v.shape {
                let _ = write!(out, " shape={} path={}", s.name(), v.path.len());
                if let (Some(a), Some(b)) = (v.path.first(), v.path.get(1)) {
                    let _ = write!(out, " span={:.1}", places::distance(a, b));
                }
            }
            if let Some(style) = &v.style {
                let look = match &style.look {
                    PathLook::Glow => "glow".to_owned(),
                    PathLook::Ribbon => "ribbon".to_owned(),
                    PathLook::Dashes => "dashes".to_owned(),
                    PathLook::Image(name) => format!("image:{name}"),
                };
                let height = style
                    .height
                    .map_or_else(|| "body".to_owned(), |h| format!("{h:.2}"));
                let _ = write!(
                    out,
                    " look={look} width={:.2} height={height} reach={:.0}",
                    style.width, style.reach
                );
                if style.from_player {
                    let _ = write!(out, " along={:.1}", v.along);
                }
            }
            if v.on_top {
                out.push_str(" on_top");
            }
            if !v.points.is_empty() {
                let pts: Vec<String> = v.points.iter().map(at).collect();
                let _ = write!(
                    out,
                    " {}=[{}]",
                    if v.line { "line" } else { "points" },
                    pts.join(", ")
                );
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Marker};
    use dereth_plugin_api::Value;

    #[test]
    fn a_marker_needs_something_to_mark_and_takes_only_its_own_fields() {
        let place = Value::map().with("ns", 42.2).with("ew", 33.8);
        let m = Marker::from_value(
            Kind::World,
            &Value::map()
                .with("position", place.clone())
                .with("label", "Here")
                .with("color", "#00FF00")
                .with("expires", 5.0),
            10.0,
        )
        .expect("valid");
        assert_eq!((m.color, m.until), (0x00FF00, Some(15.0)));
        assert!(Marker::from_value(Kind::World, &Value::map(), 0.0).is_err());
        assert!(Marker::from_value(Kind::Map, &Value::map().with("object", 5_i64), 0.0).is_err());
        assert!(Marker::from_value(
            Kind::Radar,
            &Value::map().with("object", 5_i64).with("position", place),
            0.0
        )
        .is_err());
        assert!(
            Marker::from_value(Kind::Arrow, &Value::map().with("colour", "#FFFFFF"), 0.0).is_err()
        );
    }

    fn numbers(n: &[f64]) -> Value {
        Value::List(n.iter().map(|&x| Value::from(x)).collect())
    }

    fn path(points: Value) -> Result<Marker, dereth_plugin_api::CallError> {
        Marker::from_value(
            Kind::Shape,
            &Value::map().with("shape", "path").with("points", points),
            0.0,
        )
    }

    #[test]
    fn a_packed_list_of_points_is_the_same_path_as_the_plain_list() {
        let (ns, ew, z) = ([42.15, 42.25, 42.3], [33.8, 33.8, 33.81], [1.0, 2.5, 0.0]);
        let plain = |with_z: bool| {
            Value::List(
                (0..3)
                    .map(|i| {
                        let p = Value::map().with("ns", ns[i]).with("ew", ew[i]);
                        if with_z {
                            p.with("z", z[i])
                        } else {
                            p
                        }
                    })
                    .collect(),
            )
        };
        let packed = Value::map()
            .with("ns", numbers(&ns))
            .with("ew", numbers(&ew));
        assert_eq!(path(packed.clone()), path(plain(false)));
        assert_eq!(
            path(packed.with("z", numbers(&z))),
            path(plain(true)),
            "with heights"
        );
        let cells = Value::List(
            (0..2)
                .map(|i| {
                    let f = f64::from(i);
                    Value::map()
                        .with("cell", 0x01D9_0108_i64)
                        .with("x", 10.0 + f)
                        .with("y", 20.0)
                        .with("z", 0.5 * f)
                })
                .collect(),
        );
        let packed = Value::map()
            .with("cell", Value::List(vec![Value::Int(0x01D9_0108); 2]))
            .with("x", numbers(&[10.0, 11.0]))
            .with("y", numbers(&[20.0, 20.0]))
            .with("z", numbers(&[0.0, 0.5]));
        let (a, b) = (path(packed).expect("packed"), path(cells).expect("plain"));
        assert_eq!(a, b);
        let map = |points: Value| {
            Marker::from_value(Kind::Map, &Value::map().with("points", points), 0.0)
        };
        assert_eq!(
            map(Value::map()
                .with("ns", numbers(&ns))
                .with("ew", numbers(&ew))),
            map(plain(false))
        );
    }

    #[test]
    fn a_packed_list_of_points_is_refused_for_each_fault_by_name() {
        let refused = |points: Value| match path(points) {
            Err(dereth_plugin_api::CallError::BadArgs(why)) => why,
            other => panic!("not refused: {other:?}"),
        };
        let two = numbers(&[42.1, 42.2]);
        assert_eq!(
            refused(
                Value::map()
                    .with("ns", two.clone())
                    .with("ew", numbers(&[33.8]))
            ),
            "packed points' lists are not all as long: ew has 1, ns 2"
        );
        assert_eq!(
            refused(Value::map().with("ns", two.clone()).with(
                "ew",
                Value::List(vec![Value::from(33.8), Value::from("east")])
            )),
            "packed points' ew[2] is not a number"
        );
        assert_eq!(
            refused(Value::map().with("ns", two.clone()).with("ew", 33.8)),
            "packed points' ew is a list of numbers"
        );
        assert_eq!(
            refused(
                Value::map()
                    .with("ns", two.clone())
                    .with("ew", two.clone())
                    .with("heading", two.clone())
            ),
            "packed points have no field \"heading\""
        );
        let neither =
            "packed points are lists of ns and ew, or of cell, x and y, each with z or without";
        assert_eq!(refused(Value::map().with("ns", two.clone())), neither);
        assert_eq!(
            refused(Value::map().with("x", two.clone()).with("y", two.clone())),
            neither,
            "a path's points are never in the player's landblock's frame"
        );
        assert_eq!(
            refused(
                Value::map()
                    .with("ns", two.clone())
                    .with("ew", two.clone())
                    .with("cell", Value::List(vec![Value::Int(1); 2]))
            ),
            neither
        );
        assert_eq!(
            refused(
                Value::map()
                    .with("cell", numbers(&[1.0, 2.5]))
                    .with("x", two.clone())
                    .with("y", two.clone())
            ),
            "packed points' cell[2] is not a cell id"
        );
        let many: Vec<f64> = (0..=super::MAX_POINTS)
            .map(|i| 42.0 + i as f64 * 1e-4)
            .collect();
        assert_eq!(
            refused(
                Value::map()
                    .with("ns", numbers(&many))
                    .with("ew", numbers(&vec![33.8; many.len()]))
            ),
            format!("a map marker holds at most {} points", super::MAX_POINTS)
        );
        assert!(path(
            Value::map()
                .with("ns", numbers(&many[1..]))
                .with("ew", numbers(&vec![33.8; many.len() - 1]))
        )
        .is_ok());
    }

    #[test]
    fn a_nametag_fades_over_the_last_ten_metres_of_its_range() {
        let s = super::nametag_strength;
        assert!(
            (s(10.0, 35.0) - 1.0).abs() < 1e-9,
            "whole well inside the range"
        );
        assert!(
            (s(25.0, 35.0) - 1.0).abs() < 1e-9,
            "whole until the last ten metres"
        );
        assert!(
            (s(30.0, 35.0) - 0.5).abs() < 1e-9,
            "half way through the fade"
        );
        assert!(s(35.0, 35.0).abs() < 1e-9, "gone at the end of the range");
        assert!(
            (s(9.0, 12.0) - 0.5).abs() < 1e-9,
            "a short range fades over its last half"
        );
    }
}
