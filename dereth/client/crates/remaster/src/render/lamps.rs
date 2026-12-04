//! The lamps: the scene's lights worked out per pixel, from lists of the lights that reach each
//! piece of the view.
//!
//! - **Indoors** the lamps take the place of retail's own light on rooms and on the objects in
//!   them: the static lights retail burns into a room's walls at their vertices, the moving
//!   lights it lights them with as they are drawn, and the eight lights it lights each object
//!   with at its vertices.
//!   - On a room's walls a static light's lamp is retail's burn worked out at every pixel, where
//!     retail works it out at the walls' vertices and draws between them. It holds nothing of a
//!     room from one frame to the next.
//!   - On objects a static light's lamp falls off with the square of the distance and ends
//!     smoothly at its reach. Its strength is calibrated, light by light, to retail's burn: the
//!     brightness the light gives the surfaces round it, saturation included, is the burn's
//!     ([`calibrate`]).
//!   - A moving light's lamp is retail's own light worked out at every pixel: its intensity
//!     over the distance, ended smoothly at its reach.
//!   - Objects in a room are lit by the same lamps as its walls, so a room shows retail's
//!     brightness with the light drawn where it falls.
//! - **Outdoors at night** the outdoor placements' lamps (lamp posts, lanterns, torches: their
//!   lights, their flames and their warm glowing glass) and the lights of what moves outdoors light
//!   the ground and what stands on it. Retail lights the outdoors with the sun alone; these come on
//!   as the sun goes down ([`night`]). A lamp lights a broad, soft pool ([`pool`]): brightest under
//!   it and fading smoothly to two and a half times its falloff, its own color and intensity, so
//!   it lights the street and the walls round it rather than a small bright patch. A lamp inside
//!   a house is the house's, and lights nothing outdoors. A placement's lamp glows too: what is
//!   right at it is brightened, its flame or its glass, and a soft halo stands round it
//!   (`halo.slang`), which what stands nearer the eye cuts. A flame flickers: it never repeats, a
//!   small flame faster than a large one, it goes redder as it dims, and its light sways a little.
//!
//! The view is cut into [`GRID`] pieces, its tiles of the screen by its slices of depth, and each
//! piece lists the lamps whose reach meets it (the shared passes' lists,
//! `dereth_gfx_passes::lamps`); each pixel then adds the lamps of its piece (`fs_lamps`) into
//! [`LampsPass`]'s target, the lamps' light, which the resolve adds. Its alpha says where the
//! lamps replace retail's light indoors. [`clusters`] is the same listing on the processor.

use std::collections::{BTreeMap, HashMap};

use dereth_gfx::{Device, Recorder};
use dereth_gfx_passes::lamps as shared;
pub use dereth_gfx_passes::lamps::{
    meets, Halo, LampsPlan, View, GRID, LAMP_LIGHT, PER_PIECE, SLICE_FAR, SLICE_NEAR,
};
use glam::Vec3;

use super::{shader, Targets};
use crate::scene::{BlockId, FrameDelta, Lamp, LampSource, LightKind, SceneDelta};
use crate::shaders::Entry;

/// What the lamps light. Off, the pass draws nothing and the frame is as it is without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LampSettings {
    /// Rooms and the objects in them lit by the lamps per pixel, in place of retail's light.
    pub indoor: bool,
    /// The outdoors lit at night by the lights the outdoor placements carry and the lights of
    /// what moves outdoors.
    pub outdoor: bool,
}

impl LampSettings {
    /// Nothing lit.
    pub const OFF: Self = Self {
        indoor: false,
        outdoor: false,
    };

    /// Whether anything is.
    #[must_use]
    pub const fn any(self) -> bool {
        self.indoor || self.outdoor
    }
}

/// The lamps listed at most, of each kind.
pub const MAX_LAMPS: usize = 2048;

/// How far from the eye an outdoor lamp is listed, metres.
pub const OUTDOOR_REACH: f32 = 160.0;

/// The distance a lamp's light stops growing nearer than, metres: a surface touching a lamp is
/// lit as one this far from it.
pub const SOFTEN: f32 = 0.5;

/// How a lamp's light ends at its reach: 1 near it, 0 at `d == reach`, smoothly between.
fn window(d: f32, reach: f32) -> f32 {
    if d >= reach || reach <= 0.0 {
        return 0.0;
    }
    let x = d / reach;
    let w = (1.0 - x * x * x * x).clamp(0.0, 1.0);
    w * w
}

/// A static light's lamp's light at distance `d` within reach `reach`, before its strength and
/// the surface's turn: the inverse square, ended smoothly at the reach.
#[must_use]
pub fn falloff(d: f32, reach: f32) -> f32 {
    window(d, reach) / (d * d + SOFTEN * SOFTEN)
}

/// Within how many metres a static light's own light on rooms' walls stops growing nearer: the
/// metre within which retail burns it flat.
pub const WALL_SOFTEN: f32 = 1.0;

/// Within how many metres a moving light's own light on rooms' walls is softened, as retail
/// spreading it over a wall from its corners softens it near the light.
pub const MOVING_SOFTEN: f32 = 3.0;

/// A static light's own light on a room's wall at distance `d` within reach `reach`, before its
/// strength and the surface's turn: the inverse square, softened within [`WALL_SOFTEN`] and ended
/// smoothly at the reach.
#[must_use]
pub fn wall_falloff(d: f32, reach: f32) -> f32 {
    window(d, reach) / (d * d + WALL_SOFTEN * WALL_SOFTEN)
}

/// A moving light's own light on a room's wall at distance `d` within reach `reach`, before its
/// intensity and the surface's turn: the inverse of the distance, softened within
/// [`MOVING_SOFTEN`] and ended smoothly over the last of the reach, as retail's ends there at once.
#[must_use]
pub fn wall_falloff_moving(d: f32, reach: f32) -> f32 {
    if d >= reach || reach <= 0.0 {
        return 0.0;
    }
    let x = d / reach;
    let w = 1.0 - x.powi(8);
    w * w / (d * d + MOVING_SOFTEN * MOVING_SOFTEN).sqrt()
}

/// Over how many metres behind a wall a static light's glow through it fades ([`wall_turn`]).
pub const BEHIND_FADE: f32 = 1.5;

/// How a room's wall at distance `d` from a lamp, its normal at cosine `mu` with the direction to
/// it, takes its light: turned from it less the nearer it stands, as though the lamp were
/// [`WALL_SOFTEN`] further off; a static light's wrapped as its burn is ([`turn`]) in front, and
/// from behind a third of it, fading over [`BEHIND_FADE`] with the depth behind the wall, the
/// same all over a flat wall, so a light set into a wall glows through it evenly, as retail
/// spreading its burn from the wall's corners does, with no dark hole ringed by light; a moving
/// light's the plain cosine.
#[must_use]
pub fn wall_turn(mu: f32, d: f32, wrapped: bool) -> f32 {
    if wrapped && mu < 0.0 {
        return dereth_primitives::num::math::expf(mu * d / BEHIND_FADE) / 3.0;
    }
    turn(near_turn_cosine(mu, d).max(0.0), wrapped)
}

/// How a surface at distance `d` from a lamp, its normal at cosine `mu` with the direction to
/// it, takes its light as retail turns it ([`turn`]), worked out as though the lamp were
/// [`WALL_SOFTEN`] further off.
#[must_use]
pub fn near_turn(mu: f32, d: f32, wrapped: bool) -> f32 {
    turn(near_turn_cosine(mu, d), wrapped)
}

/// The cosine `mu` of a surface at distance `d` from a lamp, as though the lamp were
/// [`WALL_SOFTEN`] further off.
fn near_turn_cosine(mu: f32, d: f32) -> f32 {
    mu * d / (d * d + WALL_SOFTEN * WALL_SOFTEN).sqrt()
}

/// Up to which brightness, against the light's color, a room's wall takes a lamp's light as it
/// is; past it the light rises ever slower toward the color.
pub const KNEE: f32 = 0.8;

/// The brightness a room's wall takes from a lamp's light `x`: `x` up to [`KNEE`], then rising
/// ever slower toward 1 with no corner, so no ring shows where a lamp's light reaches its most.
#[must_use]
pub fn shoulder(x: f32) -> f32 {
    if x <= KNEE {
        return x;
    }
    KNEE + (1.0 - KNEE) * (1.0 - dereth_primitives::num::math::expf(-(x - KNEE) / (1.0 - KNEE)))
}

/// A moving light's lamp's light at distance `d` within reach `reach`, before its intensity and
/// the surface's turn: retail's, the inverse of the distance, faded out over the last tenth of
/// the reach where retail's ends at once.
#[must_use]
pub fn falloff_moving(d: f32, reach: f32) -> f32 {
    if d >= reach || reach <= 0.0 {
        return 0.0;
    }
    ((reach - d) / (0.1 * reach)).clamp(0.0, 1.0) / d.max(1e-3)
}

/// How a surface turned to a lamp takes its light, at cosine `mu`: wrapped as retail's burn
/// turns it, lit to 120 degrees and at two thirds facing it squarely, or as a plain cosine.
#[must_use]
pub fn turn(mu: f32, wrapped: bool) -> f32 {
    if wrapped {
        ((mu + 0.5) * (2.0 / 3.0)).max(0.0)
    } else {
        mu.max(0.0)
    }
}

/// How far retail burns a static light into a room's walls, against its falloff.
pub const BURN_REACH: f32 = 1.3;

/// Retail's burn of one static light into a room's wall, a channel's share of the light's
/// color: at distance `d` from a light of `intensity` and `falloff`, on a wall whose normal
/// makes cosine `mu` with the direction to it. Flat within a metre, the inverse square beyond,
/// zero past 1.3 times the falloff and past 120 degrees, at most the light's own color.
#[must_use]
pub fn retail_burn(d: f32, mu: f32, intensity: f32, falloff: f32) -> f32 {
    let reach = falloff * BURN_REACH;
    if d >= reach || mu <= -0.5 {
        return 0.0;
    }
    let near = if d * d > 1.0 { 1.0 / (d * d) } else { 1.0 };
    ((1.0 - d / reach) * intensity * (mu + 0.5) * (2.0 / 3.0) * near).min(1.0)
}

/// Retail's fixed-function light on an object's vertex (and on a room's, for the lights that
/// move): the light's intensity times the cosine over the distance, within 1.5 times its
/// falloff, at most the light's own color.
#[must_use]
pub fn retail_point(d: f32, mu: f32, intensity: f32, falloff: f32) -> f32 {
    if d >= falloff * 1.5 || mu <= 0.0 {
        return 0.0;
    }
    (intensity * mu / d.max(1e-3)).min(1.0)
}

/// The strength a lamp of reach `reach` needs so that the brightness it gives the surfaces round
/// it (each turned to it as `wrapped` says, see [`turn`]), each at most the lamp's color, adds up
/// to what `retail` gives them (a channel's share, at a distance and a cosine): over every
/// distance to `reach`, each weighted by the area of the sphere there, and every turn of the
/// surface.
#[must_use]
pub fn calibrate(retail: impl Fn(f32, f32) -> f32, reach: f32, wrapped: bool) -> f32 {
    const DISTANCES: usize = 96;
    const TURNS: usize = 48;
    if reach <= 0.0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)] // small grid counts
    let sample =
        |k: usize, n: usize, span: f32, from: f32| from + (k as f32 + 0.5) * span / n as f32;
    let mut points = Vec::with_capacity(DISTANCES * TURNS);
    for i in 0..DISTANCES {
        let d = sample(i, DISTANCES, reach, 0.0);
        for j in 0..TURNS {
            let mu = sample(j, TURNS, 2.0, -1.0);
            points.push((d, mu, d * d));
        }
    }
    let want: f32 = points.iter().map(|&(d, mu, a)| retail(d, mu) * a).sum();
    if want <= 0.0 {
        return 0.0;
    }
    let given = |power: f32| -> f32 {
        points
            .iter()
            .map(|&(d, mu, a)| (power * turn(mu, wrapped) * falloff(d, reach)).min(1.0) * a)
            .sum()
    };
    // The brightness grows with the strength; halve the interval to the strength that gives it.
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    while given(hi) < want && hi < 1.0e7 {
        hi *= 4.0;
    }
    for _ in 0..48 {
        let mid = 0.5 * (lo + hi);
        if given(mid) < want {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// How far an indoor lamp's pool reaches on rooms' walls, against its light's falloff: the reach
/// whose rooms come out nearest Retail Look's at the four indoor stations, where retail spreads a
/// light over a wall from its corners (nearer than at 1.65 or 1.3 times; at 1.6 times the
/// hideout's floor comes out 14 display levels too bright).
pub const ROOM_RANGE: f32 = 2.0;

/// How much of a static light's light on rooms' walls is shaped as its burn falls off
/// ([`wall_falloff`]), the rest its broad pool, and how much of a moving light's as its light
/// falls off ([`wall_falloff_moving`]): the shares that bring the rooms at the four indoor
/// stations nearest Retail Look's while the hideout's floor and evenness stay with it (measured
/// 3.8 display levels off on average, against 4.1 with the pool alone; with both at 0.6, two of a
/// house's rooms came out a further 1.2 darker; with 15% more light, the hideout's floor 5.1
/// too bright).
pub const RETAIL_SHARE: f32 = 0.6;
pub const MOVING_SHARE: f32 = 0.8;

/// The strength a lamp lighting a broad pool ([`pool`]) on rooms' walls out to `reach` needs so
/// that the brightness it gives the surfaces round it (each turned to it as `wrapped` says, see
/// [`near_turn`], and eased toward its color by [`shoulder`]) adds up to what `retail` gives them
/// out to `retail_reach`: over every distance, each weighted by the area of the sphere there, and
/// every turn of the surface.
#[must_use]
pub fn calibrate_pool(
    retail: impl Fn(f32, f32) -> f32,
    retail_reach: f32,
    reach: f32,
    wrapped: bool,
) -> f32 {
    match_energy(
        retail,
        retail_reach,
        reach,
        wrapped,
        |d| pool(d, reach),
        shoulder,
    )
}

/// The strength a static light's own light on rooms' walls ([`wall_falloff`]) needs so that the
/// brightness it gives the surfaces round it (turned to it as retail's burn turns them, see
/// [`near_turn`], each eased toward the light's color by [`shoulder`]) adds up to what `retail`
/// gives them out to `reach`, weighed as [`calibrate_pool`] weighs them.
#[must_use]
pub fn calibrate_wall(retail: impl Fn(f32, f32) -> f32, reach: f32) -> f32 {
    match_energy(
        retail,
        reach,
        reach,
        true,
        |d| wall_falloff(d, reach),
        shoulder,
    )
}

/// The strength a lamp lighting `shape` (its light at a distance, before its strength and the
/// surface's turn) on rooms' walls out to `reach` needs so that the brightness it gives the
/// surfaces round it, each turned to it as `wrapped` says ([`near_turn`]: a light behind a wall
/// lights it no more than retail's burn does, so the glow through it is over and above) and eased
/// toward its color by `ease`, adds up to what
/// `retail` gives them out to `retail_reach`: over every distance, each weighted by the area of
/// the sphere there, and every turn of the surface.
fn match_energy(
    retail: impl Fn(f32, f32) -> f32,
    retail_reach: f32,
    reach: f32,
    wrapped: bool,
    shape: impl Fn(f32) -> f32,
    ease: impl Fn(f32) -> f32,
) -> f32 {
    const DISTANCES: usize = 96;
    const TURNS: usize = 48;
    let far = retail_reach.max(reach);
    if far <= 0.0 || reach <= 0.0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)] // small grid counts
    let sample =
        |k: usize, n: usize, span: f32, from: f32| from + (k as f32 + 0.5) * span / n as f32;
    let mut points = Vec::with_capacity(DISTANCES * TURNS);
    for i in 0..DISTANCES {
        let d = sample(i, DISTANCES, far, 0.0);
        for j in 0..TURNS {
            let mu = sample(j, TURNS, 2.0, -1.0);
            points.push((d, mu, d * d));
        }
    }
    let want: f32 = points
        .iter()
        .filter(|p| p.0 < retail_reach)
        .map(|&(d, mu, a)| retail(d, mu) * a)
        .sum();
    if want <= 0.0 {
        return 0.0;
    }
    let given = |power: f32| -> f32 {
        points
            .iter()
            .map(|&(d, mu, a)| ease(power * near_turn(mu, d, wrapped) * shape(d)) * a)
            .sum()
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    while given(hi) < want && hi < 1.0e7 {
        hi *= 4.0;
    }
    for _ in 0..48 {
        let mid = 0.5 * (lo + hi);
        if given(mid) < want {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// The kinds of lamp, as the shader tells them apart: a static light indoors (its turn wrapped
/// on walls), one outdoors (its pool, its turn wrapped), a moving one indoors (plain).
const KIND_STATIC: f32 = 1.0;
const KIND_OUTDOOR: f32 = 2.0;
const KIND_MOVING: f32 = 3.0;

/// One lamp as the pass lists it, in the frame's space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuLamp {
    pub position: Vec3,
    /// How far its light reaches on walls and outdoors, the farthest it reaches anything.
    pub reach: f32,
    /// How far it reaches objects indoors.
    pub object_reach: f32,
    pub color: [f32; 3],
    /// Whether it lights the indoors (the light pools) or the outdoors.
    pub indoor: bool,
    /// Whether it is a static light: on walls its lamp is retail's burn.
    pub burned: bool,
    /// Its strength on rooms' walls (its pool's at its middle), on objects indoors, and outdoors:
    /// its pool's at its middle, its night and its flame on its color.
    pub walls: f32,
    pub objects: f32,
    pub outdoors: f32,
    /// On rooms' walls, the strength of its share shaped as retail's own light; nought outdoors.
    pub core: f32,
    /// How near a surface brightens with the lamp's own glow, metres, and how much (night and
    /// flicker folded in); nought for a lamp that doesn't glow.
    pub glow_reach: f32,
    pub glow: f32,
    /// The cell an indoor lamp stands in, by its full id; nought outdoors.
    pub cell: u32,
}

/// One light's lamp, as [`Calibration::lamp`] works it out: its reach on walls and on objects,
/// and its strength on each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Calibrated {
    pub reach: f32,
    pub object_reach: f32,
    pub walls: f32,
    pub strength: f32,
    /// The strength of its share on walls shaped as retail's own light.
    pub core: f32,
}

/// Each light's lamp, worked out once per light.
#[derive(Debug, Default)]
pub struct Calibration {
    // ORDER-OK: a memo, only looked up.
    memo: HashMap<(bool, u32, u32), Calibrated>,
}

impl Calibration {
    /// The lamp of a light of `intensity` and `falloff`, burned into walls when `burned` (a
    /// static light) or lighting them as it is drawn (a moving one).
    ///
    /// On rooms' walls every light lights [`RETAIL_SHARE`] (a moving one [`MOVING_SHARE`]) of its
    /// light shaped as retail's own light falls off (a static light's matched to the burn,
    /// [`calibrate_wall`]; a moving light's at its intensity) and the rest as a broad pool
    /// ([`pool`]) out to [`ROOM_RANGE`] times its falloff, its strength matched to the light
    /// retail gives the surfaces round it: a
    /// static light's burn, its turn wrapped as the burn's is, out to 1.3 times its falloff; a
    /// moving light's retail light, its turn plain, out to 1.5 times its falloff.
    ///
    /// On objects a static light reaches as far as retail burns it, its strength matched to the
    /// burn; a moving light as far as retail lights with it, its strength its intensity: its lamp
    /// is retail's light ([`falloff_moving`]).
    ///
    /// Objects take the lamp with its turn plain, out to the falloff: retail lights an object only
    /// by the lights whose falloff meets it, and lights it at full brightness wherever it faces a
    /// strong one, which no lamp falling with distance can match.
    pub fn lamp(&mut self, burned: bool, intensity: f32, falloff: f32) -> Calibrated {
        *self
            .memo
            .entry((burned, intensity.to_bits(), falloff.to_bits()))
            .or_insert_with(|| {
                let walls_reach = falloff * ROOM_RANGE;
                let (reach, strength, walls, core) = if burned {
                    let reach = falloff * BURN_REACH;
                    let burn = |d, mu| retail_burn(d, mu, intensity, falloff);
                    (
                        reach,
                        calibrate(burn, reach, true),
                        calibrate_pool(burn, reach, walls_reach, true),
                        calibrate_wall(|d, mu| burn(d, mu) * RETAIL_SHARE, reach),
                    )
                } else {
                    let reach = falloff * 1.5;
                    let light = |d, mu| retail_point(d, mu, intensity, falloff);
                    (
                        reach,
                        intensity,
                        calibrate_pool(light, reach, walls_reach, false),
                        intensity * MOVING_SHARE,
                    )
                };
                let share = if burned { RETAIL_SHARE } else { MOVING_SHARE };
                Calibrated {
                    reach: walls_reach.max(reach),
                    object_reach: falloff.min(reach),
                    walls: walls * (1.0 - share),
                    strength,
                    core,
                }
            })
    }

    /// How many lights it has worked out.
    #[must_use]
    pub fn len(&self) -> usize {
        self.memo.len()
    }

    /// Whether it has worked none out.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.memo.is_empty()
    }
}

/// How far the outdoor lamps are lit, 0 by day to 1 at night, from the sun: they come on as it
/// sinks below about ten degrees and are full once it is down to one, and are full when it gives
/// no light at all.
#[must_use]
pub fn night(light: &crate::scene::RetailLight) -> f32 {
    let b = light.sun.length();
    let elevation = if b > 1e-4 { light.sun.z / b } else { -1.0 };
    let t = ((0.18 - elevation) / 0.16).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The intensity a flame's or a glowing pane's lamp is given, where the data carries no light for
/// it: the intensity every light the outdoor placements carry has, so a torch lights the ground as a
/// lamp post does.
const OUTDOOR_INTENSITY: f32 = 100.0;
/// How far an outdoor lamp's pool reaches against its falloff, and the least and the most it
/// reaches, metres.
const OUTDOOR_RANGE: f32 = 2.5;
const OUTDOOR_POOL: (f32, f32) = (5.0, 16.0);
/// An outdoor lamp's pool's strength at its middle, a share of the lamp's color, for a light of
/// the intensity the outdoor placements' lights carry: the ground within 12 m of Holtburg's lamp
/// posts at midnight is as much brighter for them as retail's burn of the same lights made it
/// (measured 10.6 display levels against 10.2), spread over the whole pool rather than held at the
/// clamp within 5 m of the post.
const OUTDOOR_STRENGTH: f32 = 0.85;

/// An outdoor lamp's pool at distance `d` within reach `reach`, before its strength and the
/// surface's turn: full at the lamp, fading smoothly and ever more slowly to nothing at the
/// reach, so it lights a broad space and has no hot middle.
#[must_use]
pub fn pool(d: f32, reach: f32) -> f32 {
    if d >= reach || reach <= 0.0 {
        return 0.0;
    }
    let x = d / reach;
    let w = 1.0 - x * x;
    w * w
}

/// An outdoor lamp's strength at its pool's middle, for a light of `intensity`.
fn outdoor_strength(intensity: f32) -> f32 {
    OUTDOOR_STRENGTH * (intensity / OUTDOOR_INTENSITY).clamp(0.3, 1.0)
}
/// The color a flame's warmth takes a moving light toward, and how far.
const OUTDOOR_WARM: [f32; 3] = [1.0, 0.62, 0.3];
const OUTDOOR_WARMTH: f32 = 0.5;
/// The color a flame's sprite is pulled toward, so a deep red sprite still lights the ground as
/// firelight does.
const FIRE: [f32; 3] = [1.0, 0.52, 0.18];
/// The warm light most lamps throw on the ground: their authored colors are saturated, and are
/// pulled halfway toward it.
const LAMPLIGHT: [f32; 3] = [1.0, 0.56, 0.26];
/// Two lights nearer than this, metres, are one lamp: a torch and its post, say.
const ONE_LAMP: f32 = 0.6;
/// How far from the eye a lamp stands a halo, metres, and how many do in a frame.
const HALO_REACH: f32 = 120.0;
pub const MAX_HALOS: usize = 128;

/// `c` taken a share `k` toward `to`, its brightest channel 1.
fn toward(c: [f32; 3], to: [f32; 3], k: f32) -> [f32; 3] {
    let m = [0, 1, 2].map(|i| c[i] + (to[i] - c[i]) * k);
    let top = m[0].max(m[1]).max(m[2]).max(1e-4);
    m.map(|v| v / top)
}

/// How a flame's light stands at one moment against burning steadily.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Flame {
    /// Its brightness, 1 its usual.
    brightness: f32,
    /// What its color is multiplied by besides its brightness: a dimmer flame is a redder one.
    tint: [f32; 3],
    /// How far its light stands from its place, meters.
    sway: Vec3,
}

impl Flame {
    const STEADY: Self = Self {
        brightness: 1.0,
        tint: [1.0; 3],
        sway: Vec3::ZERO,
    };
}

/// How far a flame's brightness wanders about its usual at most, a share of it, and how far a
/// draught takes it down besides.
const FLAME_WANDER: f32 = 0.3;
const FLAME_DRAUGHT: f32 = 0.15;
/// How fast a flame pulses, the slowest and the fastest drawn, times a second. A flame `d` meters
/// across pulses about `1.5 / sqrt(d)` times a second, so a candle dances and a bonfire rolls.
const FLAME_PULSE: (f32, f32) = (0.9, 3.5);
/// How much faster than red the green and the blue fall as a flame dims, as powers of its
/// brightness.
const FLAME_COOLING: [f32; 2] = [0.4, 1.0];

/// About how wide a flame is whose light reaches `falloff` meters: a larger fire lights farther.
fn flame_size(falloff: f32) -> f32 {
    (falloff * 0.04).clamp(0.05, 1.5)
}

/// Smooth noise at `t`, -1 to 1, for the flame `seed`'s strand `strand`: values at the whole
/// numbers eased between, so it never steps from frame to frame and never repeats.
fn strand(seed: u32, strand: u32, t: f32) -> f32 {
    let whole = t.floor();
    let f = t - whole;
    // LINT-OK: a whole number of seconds' lattice, far inside the type for a session's clock.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let i = whole as i32 as u32;
    let at = |k: u32| {
        let mut h = k ^ seed.rotate_left(7) ^ strand.wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 16)).wrapping_mul(0x7FEB_352D);
        h = (h ^ (h >> 15)).wrapping_mul(0x846C_A68B);
        h ^= h >> 16;
        #[allow(clippy::cast_precision_loss)] // 24 bits, exact in f32
        let v = (h >> 8) as f32 / 16_777_215.0;
        v * 2.0 - 1.0
    };
    let e = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    at(i) + (at(i.wrapping_add(1)) - at(i)) * e
}

/// A lamp's flame at `t` seconds: steady for a lamp that isn't one. Its own number keeps it from
/// moving with any other, and the same clock gives the same flame however fast it is drawn.
fn flicker(lamp: &Lamp, t: f32) -> Flame {
    use dereth_primitives::num::math;
    if !lamp.flicker {
        return Flame::STEADY;
    }
    let size = flame_size(lamp.falloff);
    let pulse = (1.5 / size.sqrt()).clamp(FLAME_PULSE.0, FLAME_PULSE.1);
    let s = lamp.seed;
    // Three octaves at unrelated rates, the slowest carrying most.
    let wander = 0.6 * strand(s, 0, t * pulse)
        + 0.28 * strand(s, 1, t * pulse * 2.31)
        + 0.12 * strand(s, 2, t * pulse * 3.93);
    // Now and then a draught catches it: it ducks and comes back.
    let draught = ((strand(s, 3, t * 0.27) - 0.3) / 0.7).max(0.0);
    let k = 1.0 + FLAME_WANDER * wander - FLAME_DRAUGHT * draught * draught;
    let lean = (0.02 + 0.04 * size).min(0.07);
    let sway = Vec3::new(
        strand(s, 4, t * pulse * 0.6),
        strand(s, 5, t * pulse * 0.6),
        0.5 * (k - 1.0) / FLAME_WANDER,
    ) * lean;
    Flame {
        brightness: k,
        tint: [
            1.0,
            math::powf(k, FLAME_COOLING[0]),
            math::powf(k, FLAME_COOLING[1]),
        ],
        sway,
    }
}

/// A linear color as a display value: the units retail gives its lights' colors in.
fn display(c: [f32; 3]) -> [f32; 3] {
    use dereth_primitives::num::math;
    c.map(|v| {
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * math::powf(v, 1.0 / 2.4) - 0.055
        }
    })
}

/// How an outdoor placement's lamp is lit, by what it is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LampShape {
    /// The color its glow and its halo show, linear, and how bright they are.
    color: [f32; 3],
    brightness: f32,
    /// Its light on what is round it: its color in display values, as retail gives a light's, its
    /// intensity, and how far its pool reaches, metres.
    light: [f32; 3],
    intensity: f32,
    reach: f32,
    /// How near a surface takes its glow, and how wide its halo stands, metres.
    glow_reach: f32,
    halo: f32,
}

fn lamp_shape(lamp: &Lamp) -> LampShape {
    let reach = (lamp.falloff * OUTDOOR_RANGE).clamp(OUTDOOR_POOL.0, OUTDOOR_POOL.1);
    match lamp.source {
        // The light the data carries: its own color and intensity.
        LampSource::Authored => LampShape {
            color: toward(lamp.color, LAMPLIGHT, 0.5),
            brightness: (lamp.intensity / 100.0).clamp(0.3, 1.0),
            light: display(lamp.color),
            intensity: lamp.intensity,
            reach,
            glow_reach: 0.32,
            halo: 1.0,
        },
        LampSource::Flame => {
            let color = toward(lamp.color, FIRE, 0.6);
            let brightness = 0.9;
            LampShape {
                color,
                brightness,
                light: display(color).map(|c| c * brightness),
                intensity: OUTDOOR_INTENSITY,
                reach,
                glow_reach: 0.25,
                halo: 0.75,
            }
        }
        LampSource::Glow => {
            let color = toward(lamp.color, LAMPLIGHT, 0.3);
            let brightness = (lamp.intensity * 0.55).clamp(0.3, 1.0);
            LampShape {
                color,
                brightness,
                light: display(color).map(|c| c * brightness),
                intensity: OUTDOOR_INTENSITY,
                reach,
                glow_reach: 0.4,
                halo: 0.85,
            }
        }
    }
}

/// The outdoor placements' lamps of `outdoor` as `frame` lights them at `t` seconds (its night
/// `n`), with their halos: the nearest first, and lamps standing in one place as one.
fn placed_lamps(
    frame: &FrameDelta,
    outdoor: &BTreeMap<BlockId, Vec<Lamp>>,
    n: f32,
    t: f32,
) -> (Vec<GpuLamp>, Vec<Halo>) {
    let eye = frame.camera.eye;
    let mut lit = Vec::new();
    for (id, lamps) in outdoor {
        let (x, y) = (i32::from(id >> 8), i32::from(id & 0xFF));
        #[allow(clippy::cast_precision_loss)] // a few hundred blocks
        let o = Vec3::new(
            (x - frame.origin[0]) as f32 * 192.0,
            (y - frame.origin[1]) as f32 * 192.0,
            0.0,
        );
        for lamp in lamps {
            let shape = lamp_shape(lamp);
            let mut position = lamp.position + o;
            position.z += super::light::lifted(frame, lamp.lifts, position);
            if position.distance(eye) > OUTDOOR_REACH + shape.reach {
                continue;
            }
            let flame = flicker(lamp, t);
            let k = n * flame.brightness;
            lit.push((
                GpuLamp {
                    position: position + flame.sway,
                    reach: shape.reach,
                    object_reach: shape.reach,
                    // Its night and its flame on its color.
                    color: [0, 1, 2].map(|c| shape.light[c] * flame.tint[c] * k),
                    indoor: false,
                    burned: true,
                    walls: 0.0,
                    objects: 0.0,
                    outdoors: outdoor_strength(shape.intensity),
                    core: 0.0,
                    glow_reach: shape.glow_reach,
                    glow: k,
                    cell: 0,
                },
                shape,
                [0, 1, 2].map(|c| shape.color[c] * flame.tint[c]),
            ));
        }
    }
    lit.sort_by(|a, b| {
        a.0.position
            .distance_squared(eye)
            .total_cmp(&b.0.position.distance_squared(eye))
    });
    let mut kept: Vec<(GpuLamp, LampShape, [f32; 3])> = Vec::with_capacity(lit.len());
    for l in lit {
        if !kept
            .iter()
            .any(|k| k.0.position.distance_squared(l.0.position) < ONE_LAMP * ONE_LAMP)
        {
            kept.push(l);
        }
    }
    let halos = kept
        .iter()
        .filter(|(l, _, _)| l.position.distance(eye) < HALO_REACH)
        .take(MAX_HALOS)
        .map(|(l, s, color)| Halo {
            position: l.position,
            size: s.halo,
            color: color.map(|c| c * s.brightness * l.glow),
        })
        .collect();
    (kept.into_iter().map(|(l, _, _)| l).collect(), halos)
}

/// The lamps of the frame as `settings` lights them at `t` seconds: the light pools for the indoors,
/// each light calibrated; and, as night comes, the outdoor placements' lamps `outdoor` (block by
/// block, in their blocks' own space) and the moving lights outdoors, within [`OUTDOOR_REACH`] of
/// the eye. With the halos of what stands at the placements' lamps.
pub fn lamps_of(
    frame: &FrameDelta,
    outdoor: &BTreeMap<BlockId, Vec<Lamp>>,
    settings: LampSettings,
    calibration: &mut Calibration,
    t: f32,
) -> (Vec<GpuLamp>, Vec<Halo>) {
    let mut out = Vec::new();
    let mut halos = Vec::new();
    let l = &frame.light;
    if settings.indoor {
        for (i, p) in l.lights.iter().enumerate().take(MAX_LAMPS) {
            if p.kind != LightKind::Point {
                continue;
            }
            let burned = i < l.statics;
            let c = calibration.lamp(burned, p.intensity, p.falloff);
            out.push(GpuLamp {
                position: p.position,
                reach: c.reach,
                object_reach: c.object_reach,
                color: p.color,
                indoor: true,
                burned,
                walls: c.walls,
                objects: c.strength,
                outdoors: 0.0,
                core: c.core,
                glow_reach: 0.0,
                glow: 0.0,
                cell: p.cell,
            });
        }
    }
    // A world that tints its sky may keep the sun up all night: its dome says when it is night.
    let n = night(l).max(super::sky::tinted_night(frame));
    if settings.outdoor && n > 0.0 {
        let eye = frame.camera.eye;
        let (mut outdoors, placed) = placed_lamps(frame, outdoor, n, t);
        if frame.landscape {
            halos = placed;
        }
        for light in frame.lamps.iter().filter(|m| m.kind == LightKind::Point) {
            // A warm pool about it, as a placement's lamp lights.
            let reach = (light.falloff * OUTDOOR_RANGE).clamp(OUTDOOR_POOL.0, OUTDOOR_POOL.1);
            if light.position.distance(eye) > OUTDOOR_REACH + reach {
                continue;
            }
            outdoors.push(GpuLamp {
                position: light.position,
                reach,
                object_reach: reach,
                color: [0, 1, 2].map(|k| {
                    (light.color[k] + (OUTDOOR_WARM[k] - light.color[k]) * OUTDOOR_WARMTH) * n
                }),
                indoor: false,
                burned: false,
                walls: 0.0,
                objects: 0.0,
                outdoors: outdoor_strength(light.intensity),
                core: 0.0,
                glow_reach: 0.0,
                glow: 0.0,
                cell: 0,
            });
        }
        // The nearest first, so a capped list keeps the ones nearest the eye.
        outdoors.sort_by(|a, b| {
            a.position
                .distance_squared(eye)
                .total_cmp(&b.position.distance_squared(eye))
        });
        outdoors.truncate(MAX_LAMPS);
        out.extend(outdoors);
    }
    (out, halos)
}

/// The most rooms one indoor lamp lights; one that reaches more lights every room.
pub const LAMP_ROOMS: usize = 16;

/// One room of the blocks held: its block, and each of its openings into another room, by that
/// room's cell id, with where the opening's middle stands in the block's own space and how far its
/// corners lie from it.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomOpenings {
    pub block: BlockId,
    pub openings: Vec<(u32, Vec3, f32)>,
}

/// The rooms of the blocks held, by their cells' full ids.
pub type Rooms = BTreeMap<u32, RoomOpenings>;

/// Where block `id`'s own space stands in the frame's.
fn block_offset(frame: &FrameDelta, id: BlockId) -> Vec3 {
    let (x, y) = (i32::from(id >> 8), i32::from(id & 0xFF));
    #[allow(clippy::cast_precision_loss)] // a few hundred blocks
    Vec3::new(
        (x - frame.origin[0]) as f32 * 192.0,
        (y - frame.origin[1]) as f32 * 192.0,
        0.0,
    )
}

/// The rooms an indoor lamp in `cell` at `at` (the frame's space) lights out to `reach`: its own,
/// and every room joined to one of those by an opening within its reach, as light passes through a
/// doorway and not through a wall. `None` where its cell is no room held, or it reaches more than
/// [`LAMP_ROOMS`]: then it lights every room.
#[must_use]
pub fn rooms_reached(
    frame: &FrameDelta,
    rooms: &Rooms,
    cell: u32,
    at: Vec3,
    reach: f32,
) -> Option<Vec<u32>> {
    rooms.get(&cell)?;
    let mut lit = vec![cell];
    let mut next = 0;
    while let Some(&id) = lit.get(next) {
        next += 1;
        let Some(room) = rooms.get(&id) else {
            continue;
        };
        let offset = block_offset(frame, room.block);
        for &(other, middle, radius) in &room.openings {
            if lit.contains(&other) || !rooms.contains_key(&other) {
                continue;
            }
            if (middle + offset).distance(at) - radius < reach {
                if lit.len() == LAMP_ROOMS {
                    return None;
                }
                lit.push(other);
            }
        }
    }
    Some(lit)
}

/// The rooms' rows the pass's constants end with, two a lamp: the keys the walls of the rooms a
/// moving light's lamp indoors lights carry in the material target (`keys`, by the rooms' cells'
/// ids), two to a word and 0xFFFF where there is none; every word all ones for a lamp that lights
/// every room.
#[must_use]
pub fn room_rows(
    frame: &FrameDelta,
    rooms: &Rooms,
    keys: &BTreeMap<u32, u32>,
    lamps: &[GpuLamp],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(lamps.len() * 32);
    for l in lamps {
        // A static light lights every room in its reach, as retail burns it into the walls; a
        // moving one only the rooms its light reaches through the doorways.
        let lit = (l.indoor && !l.burned && l.cell != 0)
            .then(|| rooms_reached(frame, rooms, l.cell, l.position, l.reach))
            .flatten()
            .and_then(|lit| {
                lit.iter()
                    .map(|id| keys.get(id).copied().filter(|k| *k < 0xFFFF))
                    .collect::<Option<Vec<u32>>>()
            });
        let mut words = [u32::MAX; LAMP_ROOMS / 2];
        if let Some(lit) = lit {
            let mut halves = [0xFFFFu32; LAMP_ROOMS];
            for (h, key) in halves.iter_mut().zip(&lit) {
                *h = *key;
            }
            for (w, pair) in words.iter_mut().zip(halves.as_chunks::<2>().0) {
                *w = pair[0] | (pair[1] << 16);
            }
        }
        for w in words {
            out.extend_from_slice(&w.to_le_bytes());
        }
    }
    out
}

/// The lamps as rows of four 32-bit values, three a lamp: where it is and its reach, its color
/// and kind, and its strengths (indoors on walls, on objects and its share of retail's own light
/// on walls; outdoors its glow's reach and its glow, and its strength) with its reach on objects.
#[must_use]
pub fn lamp_rows(lamps: &[GpuLamp]) -> Vec<u8> {
    let mut out = Vec::with_capacity(lamps.len() * 48);
    let mut f = |v: [f32; 4]| {
        for x in v {
            out.extend_from_slice(&x.to_le_bytes());
        }
    };
    for l in lamps {
        f([l.position.x, l.position.y, l.position.z, l.reach]);
        f([
            l.color[0],
            l.color[1],
            l.color[2],
            match (l.indoor, l.burned) {
                (false, _) => KIND_OUTDOOR,
                (true, true) => KIND_STATIC,
                (true, false) => KIND_MOVING,
            },
        ]);
        if l.indoor {
            f([l.walls, l.objects, l.core, l.object_reach]);
        } else {
            f([l.glow_reach, l.glow, l.outdoors, l.object_reach]);
        }
    }
    out
}

/// Each piece's lamps, as the compute pass lists them: piece `(i, j, k)` at
/// `(k * GRID[1] + j) * GRID[0] + i`, its lamps in order, at most [`PER_PIECE`].
#[must_use]
pub fn clusters(lamps: &[GpuLamp], v: &View) -> Vec<Vec<u32>> {
    let reaches: Vec<(Vec3, f32)> = lamps.iter().map(|l| (l.position, l.reach)).collect();
    shared::clusters(&reaches, v)
}

/// What the pass needs of a frame.
#[derive(Debug)]
pub struct LampInputs<'a> {
    pub frame: &'a FrameDelta,
    /// The keys the rooms' walls carry in the material target, by the rooms' cells' ids.
    pub room_keys: &'a BTreeMap<u32, u32>,
    /// The world's targets.
    pub targets: &'a Targets,
    /// Whether the scene's colors are linear this frame, as the post passes want them.
    pub linear: bool,
}

/// The lamps' pass: the shared passes' lists, light and halos with the lamps' own shading, and the
/// outdoor placements' lights of the blocks the scene holds.
#[derive(Debug)]
pub struct LampsPass {
    settings: LampSettings,
    pass: shared::LampsPass,
    /// The scene's clock when the lamps were first lit.
    lit_from: Option<f64>,
    // ORDER-OK: walked in block order; only the set matters.
    outdoor: BTreeMap<BlockId, Vec<Lamp>>,
    /// The rooms of the blocks held.
    rooms: Rooms,
    calibration: Calibration,
    last_count: u32,
    /// The last frame's lamps and how its view was cut, for [`Self::reference`].
    #[cfg(any(test, feature = "test-support"))]
    last: Option<(Vec<GpuLamp>, View)>,
    /// The last frame's halos.
    #[cfg(any(test, feature = "test-support"))]
    last_halos: Vec<Halo>,
}

impl LampsPass {
    /// The pass on `gfx`, its pipelines made, off.
    ///
    /// # Errors
    /// What the device refuses.
    pub fn new(gfx: &mut Device) -> Result<Self, dereth_gfx::Error> {
        Ok(Self {
            settings: LampSettings::OFF,
            pass: shared::LampsPass::new(gfx, shader(Entry::LampsFsLamps), super::COLOR)?,
            lit_from: None,
            outdoor: BTreeMap::new(),
            rooms: Rooms::new(),
            calibration: Calibration::default(),
            last_count: 0,
            #[cfg(any(test, feature = "test-support"))]
            last_halos: Vec::new(),
            #[cfg(any(test, feature = "test-support"))]
            last: None,
        })
    }

    /// What the lamps light from the next frame on.
    pub fn set_settings(&mut self, settings: LampSettings) {
        self.settings = settings;
    }

    /// What the lamps light.
    #[must_use]
    pub fn settings(&self) -> LampSettings {
        self.settings
    }

    /// The lamps the last frame listed.
    #[must_use]
    pub fn last_count(&self) -> u32 {
        self.last_count
    }

    /// The last frame's halos and how its view was cut.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn last_halos(&self) -> Option<(&[Halo], &View)> {
        let (_, view) = self.last.as_ref()?;
        Some((&self.last_halos, view))
    }

    /// The last frame's lamps, and each piece's list of them as [`clusters`] makes it on the
    /// processor: what the compute pass's lists are checked against.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn reference(&self) -> Option<(&[GpuLamp], Vec<Vec<u32>>)> {
        let (lamps, view) = self.last.as_ref()?;
        Some((lamps, clusters(lamps, view)))
    }

    /// How far within or beyond lamp `lamp`'s reach piece `piece` of the last frame's view lies,
    /// metres: a list that has the lamp where the reference has not, or the other way round, is
    /// only right on this edge.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn edge(&self, piece: u32, lamp: u32) -> Option<f32> {
        let (lamps, v) = self.last.as_ref()?;
        let l = lamps.get(lamp as usize)?;
        let (i, j, k) = (
            piece % GRID[0],
            (piece / GRID[0]) % GRID[1],
            piece / (GRID[0] * GRID[1]),
        );
        let (lo, hi) = v.bounds(i, j, k);
        let c = v.view.transform_point3(l.position);
        Some(c.clamp(lo, hi).distance(c) - l.reach)
    }

    /// The outdoor placements' lights of the blocks held, by block.
    #[must_use]
    pub fn outdoor(&self) -> &BTreeMap<BlockId, Vec<Lamp>> {
        &self.outdoor
    }

    /// Keep the outdoor placements' lights of the blocks the scene's changes bring, and let go
    /// of the ones of the blocks they take away.
    pub fn take(&mut self, deltas: &[SceneDelta]) {
        for d in deltas {
            match d {
                SceneDelta::BlockIn(b) | SceneDelta::BlockChanged(b) => {
                    if b.lamps.is_empty() {
                        self.outdoor.remove(&b.block);
                    } else {
                        self.outdoor.insert(b.block, b.lamps.clone());
                    }
                    self.rooms.retain(|_, r| r.block != b.block);
                    for room in &b.rooms {
                        let openings = room
                            .portals
                            .iter()
                            .filter_map(|p| {
                                // An opening may name the room beyond by the low half of its id
                                // alone, in the same block.
                                let other = match p.other? {
                                    o if o <= 0xFFFF => (room.id & 0xFFFF_0000) | o,
                                    o => o,
                                };
                                let corners: Vec<Vec3> = p
                                    .polygon
                                    .iter()
                                    .map(|c| room.frame.transform_point3(*c))
                                    .collect();
                                #[allow(clippy::cast_precision_loss)] // a few corners
                                let middle = corners.iter().copied().sum::<Vec3>()
                                    / corners.len().max(1) as f32;
                                let radius = corners
                                    .iter()
                                    .map(|c| c.distance(middle))
                                    .fold(0.0f32, f32::max);
                                Some((other, middle, radius))
                            })
                            .collect();
                        self.rooms.insert(
                            room.id,
                            RoomOpenings {
                                block: b.block,
                                openings,
                            },
                        );
                    }
                }
                SceneDelta::BlockOut(id) => {
                    self.outdoor.remove(id);
                    self.rooms.retain(|_, r| r.block != *id);
                }
                _ => {}
            }
        }
    }

    /// The frame's lamps listed, their light's target made at the world's size and their rows
    /// written; `None` when the lamps light nothing this frame.
    ///
    /// # Errors
    /// What the device refuses.
    pub fn prepare(
        &mut self,
        gfx: &mut Device,
        inputs: &LampInputs<'_>,
    ) -> Result<Option<LampsPlan>, dereth_gfx::Error> {
        self.last_count = 0;
        #[cfg(any(test, feature = "test-support"))]
        {
            self.last = None;
        }
        let frame = inputs.frame;
        let settings = crate::ac2_content::lamps_for(self.settings, frame);
        if !settings.any() {
            return Ok(None);
        }
        // The flicker follows the scene's clock, so the same frames flicker alike however fast
        // they are drawn. A clock that went back (a new scene) starts it again.
        let from = match self.lit_from {
            Some(s) if s <= frame.clock => s,
            _ => frame.clock,
        };
        self.lit_from = Some(from);
        #[allow(clippy::cast_possible_truncation)] // seconds since the lamps were first lit
        let (lamps, halos) = lamps_of(
            frame,
            &self.outdoor,
            settings,
            &mut self.calibration,
            (frame.clock - from) as f32,
        );
        let t = inputs.targets;
        let view = View {
            view: frame.camera.view,
            projection: frame.camera.projection,
            extent: (t.width, t.height),
        };
        let count = u32::try_from(lamps.len()).unwrap_or(u32::MAX);
        self.last_count = count;
        #[cfg(any(test, feature = "test-support"))]
        self.last_halos.clone_from(&halos);
        let reaches: Vec<(Vec3, f32)> = lamps.iter().map(|l| (l.position, l.reach)).collect();
        let plan = self.pass.prepare(
            gfx,
            t,
            &shared::LampsFrame {
                lamps: &lamp_rows(&lamps),
                reaches: &reaches,
                halos: &halos,
                view,
                rows: &[
                    frame_rows(&view, frame, settings),
                    room_rows(frame, &self.rooms, inputs.room_keys, &lamps),
                ]
                .concat(),
                linear: inputs.linear,
                inside: frame.landscape && !frame.light.outdoor,
            },
        )?;
        #[cfg(any(test, feature = "test-support"))]
        {
            self.last = Some((lamps, view));
        }
        Ok(Some(plan))
    }

    /// Record the lamps: their lists, then their light, from the G-buffer's targets `t`. It goes
    /// after the G-buffer and the indoor stamps, before the resolve.
    ///
    /// # Errors
    /// What the layer refuses.
    pub fn record(
        plan: &LampsPlan,
        r: &mut Recorder<'_>,
        t: &Targets,
    ) -> Result<(), dereth_gfx::Error> {
        shared::LampsPass::record(plan, r, t)
    }

    /// Record the lamps' halos over the scene's colors, for frame constants `frame`. It goes after
    /// everything the world drew, and the depth tells what stands in front of each.
    ///
    /// # Errors
    /// What the layer refuses.
    pub fn record_halos(
        plan: &LampsPlan,
        r: &mut Recorder<'_>,
        t: &Targets,
        frame: u32,
    ) -> Result<(), dereth_gfx::Error> {
        shared::LampsPass::record_halos(plan, r, t, frame)
    }

    /// The last frame's lamps' light and lamp lists, read back once the device has finished
    /// them: the light as four half floats a pixel, and each piece's lamps.
    #[cfg(any(test, feature = "test-support"))]
    pub fn read_back(&self, gfx: &mut Device) -> Option<(Vec<u8>, Vec<Vec<u32>>)> {
        self.pass.read_back(gfx)
    }
}

impl super::Renderer {
    /// The lamps' pass.
    #[must_use]
    pub fn lamps(&self) -> &LampsPass {
        &self.lamps
    }

    /// What the lamps light, from the next frame on.
    pub fn set_lamp_settings(&mut self, settings: LampSettings) {
        self.lamps.set_settings(settings);
    }

    /// The last frame's lamps' light and lamp lists, read back: see [`LampsPass::read_back`].
    #[cfg(any(test, feature = "test-support"))]
    pub fn lamp_read_back(&mut self) -> Option<(Vec<u8>, Vec<Vec<u32>>)> {
        self.lamps.read_back(&mut self.gfx)
    }
}

/// The pass's own constants, as float4 rows: the view, the projection's inverse and the view and
/// projection's inverse (four columns each), the eye, the world's size and its tiles' size, the
/// slices' near and far and how many there are, what the lamps light, and (as words) the grid
/// and how many lamps a piece lists.
fn frame_rows(v: &View, frame: &FrameDelta, settings: LampSettings) -> Vec<u8> {
    shared::frame_rows(
        v,
        frame.camera.eye,
        SOFTEN,
        [settings.indoor, settings.outdoor],
    )
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental)
    use super::*;
    use crate::scene::Light;
    use glam::Mat4;

    /// The brightness a lamp of `power` and `reach` gives the surfaces round it, as
    /// [`calibrate`] weighs them.
    fn given(power: f32, reach: f32, wrapped: bool) -> f32 {
        let mut s = 0.0;
        for i in 0..400 {
            let d = (i as f32 + 0.5) * reach / 400.0;
            for j in 0..100 {
                let mu = -1.0 + (j as f32 + 0.5) * 0.02;
                s += (power * turn(mu, wrapped) * falloff(d, reach)).min(1.0) * d * d;
            }
        }
        s
    }

    fn wanted(f: impl Fn(f32, f32) -> f32, reach: f32) -> f32 {
        let mut s = 0.0;
        for i in 0..400 {
            let d = (i as f32 + 0.5) * reach / 400.0;
            for j in 0..100 {
                let mu = -1.0 + (j as f32 + 0.5) * 0.02;
                s += f(d, mu) * d * d;
            }
        }
        s
    }

    #[test]
    fn a_calibrated_lamp_gives_the_surfaces_round_it_retails_brightness() {
        for (intensity, fall) in [(100.0, 3.0), (100.0, 10.0), (2.25, 10.0), (0.5, 4.0)] {
            for (name, f, reach, wrapped) in [
                (
                    "burn",
                    retail_burn as fn(f32, f32, f32, f32) -> f32,
                    fall * 1.3,
                    true,
                ),
                ("point", retail_point, fall * 1.5, false),
            ] {
                let power = calibrate(|d, mu| f(d, mu, intensity, fall), reach, wrapped);
                let want = wanted(|d, mu| f(d, mu, intensity, fall), reach);
                let got = given(power, reach, wrapped);
                assert!(
                    (got - want).abs() <= want * 0.02,
                    "{name} {intensity} {fall}: {got} for {want}"
                );
            }
        }
    }

    #[test]
    fn a_moving_lamp_is_retails_light_faded_out_at_its_reach() {
        assert_eq!(falloff_moving(15.0, 15.0), 0.0);
        assert!(falloff_moving(14.99, 15.0) < 1e-3);
        for d in [0.5f32, 1.0, 2.0, 4.0, 8.0, 13.4] {
            let want = retail_point(d, 1.0, 0.1, 10.0);
            let got = 0.1 * falloff_moving(d, 15.0);
            assert!((got - want).abs() <= want * 1e-5, "{d}: {got} for {want}");
        }
        assert!((falloff_moving(14.25, 15.0) * 14.25 - 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_lamp_ends_smoothly_at_its_reach_and_falls_with_the_square_nearer() {
        assert_eq!(falloff(10.0, 10.0), 0.0);
        assert!(falloff(9.99, 10.0) < 1e-5);
        let ratio = falloff(1.0, 100.0) / falloff(2.0, 100.0);
        assert!((ratio - (4.25 / 1.25)).abs() < 0.01, "{ratio}");
        assert!(falloff(0.0, 10.0) <= 1.0 / (SOFTEN * SOFTEN) + 1e-6);
    }

    #[test]
    fn retails_burn_is_flat_inside_a_metre_and_capped_at_the_lights_color() {
        assert_eq!(retail_burn(0.5, 1.0, 100.0, 10.0), 1.0);
        assert_eq!(retail_burn(13.0, 1.0, 100.0, 10.0), 0.0);
        assert_eq!(retail_burn(2.0, -0.5, 100.0, 10.0), 0.0);
        let a = retail_burn(5.0, 1.0, 1.0, 10.0);
        let want = (1.0 - 5.0 / 13.0) * 1.5 * (2.0 / 3.0) / 25.0;
        assert!((a - want).abs() < 1e-6, "{a} {want}");
        assert_eq!(retail_point(16.0, 1.0, 100.0, 10.0), 0.0);
        assert!((retail_point(4.0, 0.5, 2.0, 10.0) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn a_wrapped_turn_lights_to_120_degrees_and_a_plain_one_to_90() {
        assert!((turn(1.0, true) - 1.0).abs() < 1e-6);
        assert!((turn(0.0, true) - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(turn(-0.5, true), 0.0);
        assert_eq!(turn(-0.9, true), 0.0);
        assert_eq!(turn(1.0, false), 1.0);
        assert_eq!(turn(0.0, false), 0.0);
        assert_eq!(turn(-0.3, false), 0.0);
    }

    #[test]
    fn the_lamps_come_on_as_the_sun_goes_down() {
        let mut l = crate::scene::RetailLight {
            sun: Vec3::new(0.0, 1.0, 1.0),
            ..Default::default()
        };
        assert_eq!(night(&l), 0.0);
        l.sun = Vec3::new(0.0, 1.0, 0.0);
        assert_eq!(night(&l), 1.0);
        l.sun = Vec3::ZERO;
        assert_eq!(night(&l), 1.0);
        l.sun = Vec3::new(0.0, 0.995, 0.1);
        let n = night(&l);
        assert!(n > 0.0 && n < 1.0, "{n}");
    }

    fn view() -> View {
        View {
            view: Mat4::IDENTITY,
            projection: dereth_render::glam_math::mat4::perspective_lh(
                1.0,
                16.0 / 9.0,
                0.25,
                1000.0,
            ),
            extent: (1600, 900),
        }
    }

    fn lamp(at: Vec3, reach: f32) -> GpuLamp {
        GpuLamp {
            position: at,
            reach,
            object_reach: reach,
            color: [1.0; 3],
            indoor: true,
            burned: true,
            walls: 1.0,
            objects: 1.0,
            outdoors: 0.0,
            core: 0.0,
            glow_reach: 0.0,
            glow: 0.0,
            cell: 0,
        }
    }

    #[test]
    fn a_lamp_is_listed_in_every_piece_its_reach_meets_and_in_no_other() {
        let v = view();
        // A lamp 10 m straight ahead, reaching 2 m: the middle tiles, the slices round 10 m.
        let lists = clusters(&[lamp(Vec3::new(0.0, 0.0, 10.0), 2.0)], &v);
        let listed: Vec<(u32, u32, u32)> = lists
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.is_empty())
            .map(|(n, _)| {
                let n = u32::try_from(n).unwrap();
                (
                    n % GRID[0],
                    (n / GRID[0]) % GRID[1],
                    n / (GRID[0] * GRID[1]),
                )
            })
            .collect();
        for (i, j) in [(7, 4), (8, 4)] {
            assert!(
                listed.iter().any(|&(a, b, _)| (a, b) == (i, j)),
                "tile {i} {j}"
            );
        }
        for &(i, j, k) in &listed {
            let (lo, hi) = v.bounds(i, j, k);
            assert!(meets(Vec3::new(0.0, 0.0, 10.0), 2.0, lo, hi));
            assert!(View::slice_depth(k + 1) >= 8.0 && View::slice_depth(k) <= 12.0);
            assert!((3..=12).contains(&i) && (1..=7).contains(&j), "{i} {j}");
        }
        // Behind the eye: listed nowhere.
        let behind = clusters(&[lamp(Vec3::new(0.0, 0.0, -10.0), 2.0)], &v);
        assert!(behind.iter().all(Vec::is_empty));
    }

    #[test]
    fn a_piece_lists_at_most_its_share_and_keeps_the_first() {
        let v = view();
        let many: Vec<GpuLamp> = (0..100)
            .map(|_| lamp(Vec3::new(0.0, 0.0, 10.0), 50.0))
            .collect();
        let lists = clusters(&many, &v);
        let full = lists.iter().find(|l| !l.is_empty()).expect("listed");
        assert_eq!(full.len(), PER_PIECE as usize);
        assert_eq!(full[0], 0);
        assert_eq!(full[full.len() - 1], PER_PIECE - 1);
    }

    #[test]
    fn the_indoors_takes_the_pools_and_the_outdoors_its_lamps_only_at_night() {
        let mut frame = FrameDelta::default();
        frame.light.lights = vec![
            Light {
                kind: LightKind::Point,
                cell: 0x0100_0100,
                position: Vec3::new(1.0, 2.0, 3.0),
                direction: Vec3::ZERO,
                color: [1.0, 0.5, 0.25],
                intensity: 100.0,
                falloff: 4.0,
                cone_angle: 0.0,
                own: None,
            },
            Light {
                kind: LightKind::Point,
                cell: 0x0100_0100,
                position: Vec3::new(0.0, 0.0, 2.0),
                direction: Vec3::ZERO,
                color: [1.0; 3],
                intensity: 2.25,
                falloff: 10.0,
                cone_angle: 0.0,
                own: None,
            },
        ];
        frame.light.statics = 1;
        frame.light.sun = Vec3::new(0.0, 1.0, 1.0);
        frame.origin = [0xA9, 0xB4];
        let mut outdoor = BTreeMap::new();
        outdoor.insert(
            crate::scene::block_id(0xAA, 0xB4),
            vec![Lamp {
                source: LampSource::Authored,
                flicker: false,
                seed: 0,
                position: Vec3::new(10.0, 10.0, 4.0),
                lifts: [0.0; 2],
                color: [1.0, 0.8, 0.5],
                intensity: 1.0,
                falloff: 6.0,
            }],
        );
        let mut c = Calibration::default();
        let all = LampSettings {
            indoor: true,
            outdoor: true,
        };
        let (day, no_halos) = lamps_of(&frame, &outdoor, all, &mut c, 0.0);
        assert!(no_halos.is_empty(), "no halo by day");
        assert_eq!(day.len(), 2, "by day, the pools alone");
        let burn = |d, mu| retail_burn(d, mu, 100.0, 4.0);
        let moving = |d, mu| retail_point(d, mu, 2.25, 10.0);
        assert_eq!(
            (day[0].walls, day[0].objects, day[1].walls, day[1].objects),
            (
                calibrate_pool(burn, 5.2, 8.0, true) * (1.0 - RETAIL_SHARE),
                calibrate(burn, 5.2, true),
                calibrate_pool(moving, 15.0, 20.0, false) * (1.0 - MOVING_SHARE),
                2.25
            ),
            "on walls each light's pool matched to retail's light, for the share that is not \
             retail's own; on objects a static light by its burn and a moving one its intensity"
        );
        assert_eq!(
            (day[0].core, day[1].core),
            (
                calibrate_wall(|d, mu| burn(d, mu) * RETAIL_SHARE, 5.2),
                2.25 * MOVING_SHARE
            ),
            "on walls the rest shaped as retail's own light, a static light's matched to its burn"
        );
        assert_eq!(
            (
                day[0].reach,
                day[0].object_reach,
                day[1].reach,
                day[1].object_reach
            ),
            (8.0, 4.0, 20.0, 10.0),
            "walls as far as the pools reach, objects as far as retail chooses their lights"
        );
        assert!(day[0].burned && !day[1].burned);
        frame.light.sun = Vec3::ZERO;
        frame.camera.eye = Vec3::new(190.0, 0.0, 2.0);
        let (night, _) = lamps_of(&frame, &outdoor, all, &mut c, 0.0);
        assert_eq!(night.len(), 3);
        let o = night[2];
        assert!(!o.indoor && o.outdoors > 0.0);
        assert_eq!(
            o.position,
            Vec3::new(202.0, 10.0, 4.0),
            "the block's offset"
        );
        assert!(lamps_of(&frame, &outdoor, LampSettings::OFF, &mut c, 0.0)
            .0
            .is_empty());
        assert_eq!(c.len(), 2, "the indoor lights alone are calibrated");
    }

    fn street(lamps: Vec<Lamp>) -> (FrameDelta, BTreeMap<BlockId, Vec<Lamp>>) {
        let frame = FrameDelta {
            landscape: true,
            origin: [0xA9, 0xB4],
            ..FrameDelta::default()
        };
        let mut outdoor = BTreeMap::new();
        outdoor.insert(crate::scene::block_id(0xA9, 0xB4), lamps);
        (frame, outdoor)
    }

    fn at(position: Vec3, source: LampSource) -> Lamp {
        Lamp {
            source,
            flicker: false,
            seed: 0,
            position,
            lifts: [0.0; 2],
            color: [1.0, 0.9, 0.7],
            intensity: 100.0,
            falloff: 6.0,
        }
    }

    const OUTDOORS: LampSettings = LampSettings {
        indoor: false,
        outdoor: true,
    };

    /// A placement's lamp at night glows and stands a halo, and a flame's is smaller than a lamp's;
    /// a moving light does neither.
    #[test]
    fn a_placements_lamp_glows_and_stands_a_halo_at_night() {
        let (mut frame, outdoor) = street(vec![
            at(Vec3::new(5.0, 0.0, 2.0), LampSource::Authored),
            at(Vec3::new(50.0, 0.0, 2.0), LampSource::Flame),
        ]);
        frame.lamps = vec![Light {
            kind: LightKind::Point,
            cell: 0,
            position: Vec3::new(20.0, 0.0, 2.0),
            direction: Vec3::ZERO,
            color: [1.0; 3],
            intensity: 1.0,
            falloff: 5.0,
            cone_angle: 0.0,
            own: None,
        }];
        let mut c = Calibration::default();
        let (lamps, halos) = lamps_of(&frame, &outdoor, OUTDOORS, &mut c, 0.0);
        assert_eq!(lamps.len(), 3);
        assert_eq!(halos.len(), 2, "the placements' lamps alone");
        assert_eq!((halos[0].size, halos[1].size), (1.0, 0.75));
        assert_eq!(lamps[0].glow, 1.0);
        assert_eq!(lamps[1].glow, 0.0, "the moving light, second nearest");
        assert_eq!((lamps[0].glow_reach, lamps[2].glow_reach), (0.32, 0.25));
    }

    /// Two lights standing in one place are one lamp, and past its reach a lamp stands no halo.
    #[test]
    fn lamps_in_one_place_are_one_and_a_far_lamp_stands_no_halo() {
        let (frame, outdoor) = street(vec![
            at(Vec3::new(5.0, 0.0, 2.0), LampSource::Authored),
            at(Vec3::new(5.3, 0.0, 2.0), LampSource::Flame),
            at(Vec3::new(150.0, 0.0, 2.0), LampSource::Authored),
        ]);
        let mut c = Calibration::default();
        let (lamps, halos) = lamps_of(&frame, &outdoor, OUTDOORS, &mut c, 0.0);
        assert_eq!(lamps.len(), 2);
        assert_eq!(halos.len(), 1);
    }

    /// Only a flame flickers, the same however fast it is drawn, and its pool and halo with it.
    #[test]
    fn a_flame_flickers_with_the_clock_and_a_lamp_holds_steady() {
        let mut flame = at(Vec3::new(5.0, 0.0, 2.0), LampSource::Flame);
        flame.flicker = true;
        let steady = at(Vec3::new(40.0, 0.0, 2.0), LampSource::Authored);
        let (frame, outdoor) = street(vec![flame, steady]);
        let mut c = Calibration::default();
        let (a, ha) = lamps_of(&frame, &outdoor, OUTDOORS, &mut c, 1.0);
        let (b, hb) = lamps_of(&frame, &outdoor, OUTDOORS, &mut c, 1.3);
        assert_ne!(a[0].color, b[0].color, "the flame");
        assert_ne!(ha[0].color, hb[0].color, "its halo");
        assert_eq!(a[1].color, b[1].color, "the lamp");
        let (again, _) = lamps_of(&frame, &outdoor, OUTDOORS, &mut c, 1.0);
        assert_eq!(again[0].color, a[0].color, "by the clock");
    }

    /// An outdoor lamp lights a broad pool of its own color: its strength at the middle for its
    /// intensity, reaching two and a half times its falloff. A flame, which carries no light of its own, is as
    /// strong as the lights the outdoor placements carry, and a moving light's pool is lit as a
    /// placement's. As the night comes the color is dimmed, not the reach.
    #[test]
    fn an_outdoor_lamp_lights_a_broad_pool_of_its_own_light() {
        let mut lamp = at(Vec3::new(5.0, 0.0, 2.0), LampSource::Authored);
        lamp.intensity = 50.0;
        let (mut frame, outdoor) =
            street(vec![lamp, at(Vec3::new(40.0, 0.0, 2.0), LampSource::Flame)]);
        frame.lamps = vec![Light {
            kind: LightKind::Point,
            cell: 0,
            position: Vec3::new(20.0, 0.0, 2.0),
            direction: Vec3::ZERO,
            color: [1.0; 3],
            intensity: 100.0,
            falloff: 5.0,
            cone_angle: 0.0,
            own: None,
        }];
        let mut c = Calibration::default();
        let (lamps, _) = lamps_of(&frame, &outdoor, OUTDOORS, &mut c, 0.0);
        let (lamp, moving, flame) = (lamps[0], lamps[1], lamps[2]);
        assert!(!lamp.indoor && !moving.indoor);
        assert_eq!(
            (lamp.reach, lamp.outdoors),
            (15.0, OUTDOOR_STRENGTH * 0.5),
            "two and a half times its falloff, its strength by its intensity"
        );
        assert_eq!(
            (flame.outdoors, moving.outdoors),
            (OUTDOOR_STRENGTH, OUTDOOR_STRENGTH)
        );
        assert_eq!(moving.reach, 12.5);
        let want = display([1.0, 0.9, 0.7]);
        assert_eq!(lamp.color, want, "the night full, the color its own");
        assert!(
            (want[1] - 0.955).abs() < 1e-3 && (want[2] - 0.854).abs() < 1e-3,
            "{want:?}"
        );
        let kind = |l: &GpuLamp| f32::from_le_bytes(lamp_rows(&[*l])[28..32].try_into().unwrap());
        assert_eq!((kind(&lamp), kind(&moving)), (KIND_OUTDOOR, KIND_OUTDOOR));
        frame.light.sun = Vec3::new(0.0, 0.995, 0.1);
        let n = night(&frame.light);
        let (dusk, _) = lamps_of(&frame, &outdoor, OUTDOORS, &mut c, 0.0);
        assert_eq!(
            (dusk[0].reach, dusk[0].outdoors),
            (lamp.reach, lamp.outdoors)
        );
        for (d, w) in dusk[0].color.iter().zip(want) {
            assert!((d - w * n).abs() < 1e-6, "{d} for {w} at night {n}");
        }
    }

    /// An outdoor lamp's pool is full at the lamp and fades smoothly, never rising, to nothing at
    /// its reach: half its middle's light a little past half way out.
    #[test]
    fn an_outdoor_pool_fades_smoothly_from_its_middle_to_its_reach() {
        assert_eq!(pool(0.0, 12.0), 1.0);
        assert_eq!(pool(12.0, 12.0), 0.0);
        assert!(pool(11.99, 12.0) < 1e-5);
        let mut last = 1.0;
        for k in 1..120 {
            let v = pool(k as f32 * 0.1, 12.0);
            assert!(v < last && last - v < 0.02, "{k}: {v} after {last}");
            last = v;
        }
        assert!((pool(0.5412 * 12.0, 12.0) - 0.5).abs() < 0.01);
    }

    /// A pool calibrated to a light gives the surfaces round it the light's brightness, and fades to
    /// nothing at its reach with no rim.
    #[test]
    fn a_rooms_pool_gives_the_surfaces_round_it_retails_brightness() {
        for (intensity, fall) in [(100.0, 4.0), (100.0, 8.0), (50.0, 3.0)] {
            let burn = |d, mu| retail_burn(d, mu, intensity, fall);
            let (reach, pool_reach) = (fall * BURN_REACH, fall * ROOM_RANGE);
            let power = calibrate_pool(burn, reach, pool_reach, true);
            let (mut want, mut got) = (0.0, 0.0);
            for i in 0..400 {
                let d = (i as f32 + 0.5) * pool_reach / 400.0;
                for j in 0..100 {
                    let mu = -1.0 + (j as f32 + 0.5) * 0.02;
                    if d < reach {
                        want += burn(d, mu) * d * d;
                    }
                    got += shoulder(power * near_turn(mu, d, true) * pool(d, pool_reach)) * d * d;
                }
            }
            assert!(
                (got - want).abs() <= want * 0.02,
                "{intensity} {fall}: {got} for {want}"
            );
            // No rim: by the last twentieth of its reach the pool has all but gone, where the
            // burn ends at its reach from a fifth of the light's color or more.
            let edge = 0.95 * pool_reach;
            assert!(
                power * pool(edge, pool_reach) < 0.1,
                "{intensity} {fall}: {power}"
            );
        }
    }

    /// A wall's light has no edge: along a wall a light stands half a metre in front of, or a
    /// third of a metre behind (a torch set into it), the light every lamp of a static and a
    /// moving light gives changes its slope by under a thousandth of the light's color from one
    /// centimetre to the next (measured at most 0.0001, and 0.006 where a light's light stopped
    /// at its color), with no ring where a light reaches its most or ends; and the wall
    /// a static light is set into is lit all round it, as retail's burn lights it, with no dark
    /// hole.
    #[test]
    fn a_walls_light_bends_smoothly_and_has_no_dark_hole_round_a_light_set_into_it() {
        let mut c = Calibration::default();
        for (burned, intensity, fall) in [(true, 100.0, 4.0), (true, 1.6, 6.0), (false, 2.25, 10.0)]
        {
            let lamp = c.lamp(burned, intensity, fall);
            let shape = |d: f32| {
                if burned {
                    wall_falloff(d, fall * BURN_REACH)
                } else {
                    wall_falloff_moving(d, fall * 1.5)
                }
            };
            for depth in [0.5f32, -0.33] {
                // The wall's light at `x` metres along it from the foot of the light.
                let at = |x: f32| {
                    let d = (x * x + depth * depth).sqrt();
                    let t = wall_turn(depth / d, d, burned);
                    shoulder(t * (lamp.walls * pool(d, lamp.reach) + lamp.core * shape(d)))
                };
                let step = 0.01;
                let mut worst = 0.0f32;
                for i in 1..2500 {
                    #[allow(clippy::cast_precision_loss)] // a small count
                    let x = i as f32 * step;
                    let bend = at(x + step) - 2.0 * at(x) + at(x - step);
                    worst = worst.max(bend.abs());
                }
                assert!(
                    worst < 0.001,
                    "{burned} {intensity} {fall} {depth}: bends {worst}"
                );
                if burned && depth < 0.0 {
                    for i in 0..100 {
                        #[allow(clippy::cast_precision_loss)] // a small count
                        let x = i as f32 * 0.01;
                        assert!(at(x) > 0.0, "{burned} {intensity} {fall}: dark at {x}");
                    }
                }
            }
        }
    }

    /// Rooms joined by an opening: a light reaches the rooms whose openings stand within its reach
    /// of it, through one room into the next, and no room it has no opening to; a room no block
    /// holds leaves it lighting every room.
    #[test]
    fn a_moving_lights_lamp_keeps_to_the_rooms_its_light_reaches_through_doorways() {
        let frame = FrameDelta {
            origin: [0x01, 0x9E],
            ..FrameDelta::default()
        };
        let block = crate::scene::block_id(0x01, 0x9E);
        let room = |openings: Vec<(u32, Vec3, f32)>| RoomOpenings { block, openings };
        let mut rooms = Rooms::new();
        // A row of rooms 1-2-3 with doorways at x = 10 and x = 20, and room 4 off room 1 at y = 30.
        rooms.insert(
            1,
            room(vec![
                (2, Vec3::new(10.0, 0.0, 1.0), 1.0),
                (4, Vec3::new(0.0, 30.0, 1.0), 1.0),
            ]),
        );
        rooms.insert(
            2,
            room(vec![
                (1, Vec3::new(10.0, 0.0, 1.0), 1.0),
                (3, Vec3::new(20.0, 0.0, 1.0), 1.0),
            ]),
        );
        rooms.insert(3, room(vec![(2, Vec3::new(20.0, 0.0, 1.0), 1.0)]));
        rooms.insert(4, room(vec![(1, Vec3::new(0.0, 30.0, 1.0), 1.0)]));
        let at = Vec3::new(5.0, 0.0, 1.0);
        assert_eq!(rooms_reached(&frame, &rooms, 1, at, 8.0), Some(vec![1, 2]));
        assert_eq!(
            rooms_reached(&frame, &rooms, 1, at, 18.0),
            Some(vec![1, 2, 3])
        );
        assert_eq!(rooms_reached(&frame, &rooms, 1, at, 3.0), Some(vec![1]));
        assert_eq!(rooms_reached(&frame, &rooms, 9, at, 8.0), None);
        let mut l = lamp(at, 8.0);
        l.burned = false;
        l.cell = 1;
        let keys: BTreeMap<u32, u32> = [(1, 7), (2, 8), (3, 9), (4, 10)].into_iter().collect();
        let rows = room_rows(&frame, &rooms, &keys, &[l]);
        let words: Vec<u32> = rows
            .as_chunks::<4>()
            .0
            .iter()
            .map(|w| u32::from_le_bytes(*w))
            .collect();
        assert_eq!(words[0], 7 | (8 << 16), "the keys of rooms 1 and 2");
        assert!(words[1..].iter().all(|w| *w == u32::MAX));
        l.burned = true;
        let rows = room_rows(&frame, &rooms, &keys, &[l]);
        assert!(
            rows.iter().all(|b| *b == 0xFF),
            "a static light lights every room"
        );
    }

    /// A lamp stands as high as its placement is drawn on the ground.
    #[test]
    fn a_lamp_stands_as_high_as_its_placement_is_lifted() {
        let mut lamp = at(Vec3::new(5.0, 0.0, 2.0), LampSource::Authored);
        lamp.lifts = [0.75; 2];
        let (frame, outdoor) = street(vec![lamp]);
        let mut c = Calibration::default();
        let (lamps, halos) = lamps_of(&frame, &outdoor, OUTDOORS, &mut c, 0.0);
        assert_eq!(lamps[0].position.z, 2.75);
        assert_eq!(halos[0].position.z, 2.75);
    }

    /// A flame of `falloff` and its own number `seed`, its brightness every `step` seconds.
    fn burning(seed: u32, falloff: f32, step: f32, n: usize) -> Vec<f32> {
        let mut lamp = at(Vec3::ZERO, LampSource::Flame);
        lamp.flicker = true;
        lamp.seed = seed;
        lamp.falloff = falloff;
        (0..n)
            .map(|k| flicker(&lamp, k as f32 * step).brightness)
            .collect()
    }

    fn mean(v: &[f32]) -> f32 {
        v.iter().sum::<f32>() / v.len() as f32
    }

    /// A flame never goes out nor flares past what reads as a flame, and from one frame to the
    /// next at 60 a second it never steps.
    #[test]
    fn a_flame_stays_a_flame_and_never_steps_between_frames() {
        for seed in 0..32 {
            for falloff in [1.0, 6.0, 30.0] {
                let v = burning(seed * 7_919, falloff, 1.0 / 60.0, 3_600);
                for &k in &v {
                    assert!((0.55..=1.35).contains(&k), "{seed} {falloff}: {k}");
                }
                let step = v
                    .windows(2)
                    .map(|w| (w[1] - w[0]).abs())
                    .fold(0.0f32, f32::max);
                assert!(step < 0.1, "{seed} {falloff}: {step} in a frame");
            }
        }
    }

    /// How often a flame of `falloff` crosses its middle, times a second, over many flames.
    fn pace(falloff: f32) -> f32 {
        let mut crossings = 0;
        for seed in 0..100 {
            let v = burning(seed * 131 + 3, falloff, 0.01, 2_000);
            let m = mean(&v);
            crossings += v
                .windows(2)
                .filter(|w| (w[0] - m) * (w[1] - m) < 0.0)
                .count();
        }
        crossings as f32 / (100.0 * 20.0)
    }

    /// A small flame dances faster than a large one: a candle's light quicker than a torch's, a
    /// torch's than a bonfire's.
    #[test]
    fn a_small_flame_dances_faster_than_a_large_one() {
        let (candle, torch, bonfire) = (pace(1.5), pace(12.0), pace(37.5));
        assert!(candle > torch * 1.3, "{candle} against {torch}");
        assert!(torch > bonfire * 1.3, "{torch} against {bonfire}");
    }

    /// Two flames don't move together, one flame doesn't repeat itself, and the same clock gives
    /// the same flame.
    #[test]
    fn two_flames_move_apart_and_neither_repeats() {
        let (a, b) = (burning(1, 6.0, 0.02, 2_000), burning(2, 6.0, 0.02, 2_000));
        let (ma, mb) = (mean(&a), mean(&b));
        let var = |v: &[f32], m: f32| v.iter().map(|x| (x - m) * (x - m)).sum::<f32>();
        let r = a
            .iter()
            .zip(&b)
            .map(|(x, y)| (x - ma) * (y - mb))
            .sum::<f32>()
            / (var(&a, ma) * var(&b, mb)).sqrt();
        assert!(r.abs() < 0.3, "the two move together: {r}");
        let v = burning(77, 6.0, 0.02, 12_000);
        let m = mean(&v);
        let whole = var(&v, m);
        for lag in (150..6_000).step_by(29) {
            let c: f32 = (0..v.len() - lag)
                .map(|i| (v[i] - m) * (v[i + lag] - m))
                .sum();
            assert!(c / whole < 0.45, "it comes round again {lag} steps on");
        }
        let mut lamp = at(Vec3::ZERO, LampSource::Flame);
        lamp.flicker = true;
        assert_eq!(flicker(&lamp, 321.5), flicker(&lamp, 321.5));
    }

    /// As a flame dims its light goes redder and as it brightens yellower; its light sways a few
    /// centimeters, where a steady lamp's holds still.
    #[test]
    fn a_dimmer_flame_is_redder_and_its_light_sways_a_little() {
        let mut lamp = at(Vec3::ZERO, LampSource::Flame);
        lamp.flicker = true;
        let mut dim = 0;
        let mut bright = 0;
        for k in 0..4_000 {
            let f = flicker(&lamp, k as f32 * 0.013);
            assert!(f.sway.length() < 0.1, "{:?}", f.sway);
            if f.brightness < 0.95 {
                dim += 1;
                assert!(f.tint[2] < f.tint[1] && f.tint[1] < 1.0, "{f:?}");
            } else if f.brightness > 1.05 {
                bright += 1;
                assert!(f.tint[2] > f.tint[1] && f.tint[1] > 1.0, "{f:?}");
            }
        }
        assert!(dim > 100 && bright > 100, "{dim} dim and {bright} bright");
        let steady = at(Vec3::ZERO, LampSource::Authored);
        assert_eq!(flicker(&steady, 5.0), Flame::STEADY);
    }
}
