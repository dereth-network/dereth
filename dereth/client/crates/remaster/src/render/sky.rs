//! The sky and its atmosphere: a physical sky drawn over the authored sky dome by day, and a veil
//! of haze over the horizon, both from the shared passes' scattering atmosphere
//! ([`dereth_gfx_passes::sky`]), calibrated to the day's weather and the fog the frame's intent
//! gives.
//!
//! - **The tables.** The air depends on the day's weather; the shared passes draw the tables
//!   again when it changes, and the sky as seen from the eye when the sun or the eye moves.
//! - **The sky.** The authored dome is drawn first, as retail draws it; then the physical sky over
//!   it, as opaque as the weather's share of the day (none at night, where the authored dark sky
//!   and its stars stay); then the stars, the sun, the moons and the clouds, as retail draws them;
//!   then the veil over the horizon, toward the sky's own colour there by day and the fog's by
//!   night. All of it in display values, as the rest of the world.

use dereth_gfx::{
    ColorAttachment, ColorTarget, Cull, Device, Draw, Format, GraphicsDesc, Load, Pipeline,
    RasterPass, Recorder, Rect, Shader, Texture, TextureDesc, TextureUsage,
};
use dereth_gfx_passes::sky::{Air, Sky, SkyLight};
use dereth_primitives::num::math;
use glam::{Mat4, Vec2, Vec3, Vec4};

use super::scene::NONE;
use super::PerFrame;
use crate::scene::{Camera, FrameDelta, SkyObject};
use crate::shaders::{spirv, Entry};

pub use dereth_gfx_passes::sky::{EXPOSURE, PLANET_RADIUS_KM, TOP_RADIUS_KM};

/// The sky's settings.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SkySettings {
    /// The physical sky over the authored dome, and the veil over the horizon.
    pub atmosphere: bool,
    /// The fog drawn from its volume. With no glow it is retail's range fog.
    pub fog: bool,
    /// How strongly the fog scatters the sun toward the eye where the sun reaches it: 0 none.
    pub glow: f32,
    /// How much of what lies at and past the fog's end comes through it, 0 none: the far ground
    /// drawn past where the game's fog ends keeps its shape and color.
    pub far_keep: f32,
    /// How deep the clear air is that the sun shows shafts in, besides the fog, across the reach
    /// of the sun's shadows: 0 none. Deeper as the sun sinks, and where the eye stands in shade.
    pub air: f32,
}

/// God Rays' low and high: the fog's glow toward the sun, and the clear air's depth.
const GOD_RAYS: [(f32, f32); 2] = [(0.04, 0.5), (0.08, 1.0)];
/// How many times deeper the clear air is with the sun on the horizon than overhead, besides
/// once, and where all round the eye stands in shade than in the open.
const AIR_LOW_SUN: f32 = 1.5;
const AIR_IN_SHADE: f32 = 1.0;

impl SkySettings {
    /// These settings with God Rays at `level`, 0 off, 1 low, 2 high: the glow and the clear air
    /// its strength gives, none while off.
    #[must_use]
    pub fn with_god_rays(self, level: u32) -> Self {
        let (glow, air) = match level {
            0 => (0.0, 0.0),
            1 => GOD_RAYS[0],
            _ => GOD_RAYS[1],
        };
        Self { glow, air, ..self }
    }
}

/// The fog volume's columns, rows and slices, its nearest distance, and the forward
/// scattering's asymmetry.
const FOG_GRID: (u32, u32, u32) = (160, 90, 64);
const FOG_NEAR: f32 = 1.0;
const FOG_G: f32 = 0.6;
/// How far past its end, as a share of it, the fog's volume reaches while the far ground keeps
/// its color through it.
const FAR_SPAN: f32 = 4.0;

/// With an art pack, the low haze: where it begins however near the fog starts, over how many
/// metres past that it eases in, how far it thins with height, the least and the most its density
/// differs from its density at the eye's height, its depth at night over the fog's range, how
/// thicker than the real air the air is drawn, and how steeply the haze thickens with distance.
const HAZE_NEAR: f32 = 80.0;
const HAZE_SOFT_START: f32 = 150.0;
const HAZE_HEIGHT_SCALE: f32 = 450.0;
const HAZE_DENSITY: (f32, f32) = (0.5, 1.3);
const NIGHT_HAZE_DEPTH: f32 = 0.75;
const AERIAL_THICKNESS: f32 = 4.0;
const HAZE_CURVE: f32 = 1.7;
/// How much of the haze's color is the sky's by full day, how much brighter it glows looking at
/// the sun, over how many metres that glow builds up, and how far its depth leans toward the blue.
const PHYSICAL_HAZE_SHARE: f32 = 0.9;
const HAZE_GLOW: f32 = 1.5;
const HAZE_GLOW_REACH: f32 = 300.0;
const HAZE_BLUE: f32 = 0.75;
/// Where along the way to where the land ends it starts to fade, and how much of it the haze takes
/// at its very end; and how much of the far ground's horizon the haze takes its depth over.
const EDGE_FADE_START: f32 = 0.85;
const EDGE_FADE_SHARE: f32 = 0.3;
const FAR_HAZE_REACH: f32 = 0.85;
/// The fog the haze is set by on an hour that has none: a clear day's.
const CLEAR_DAY_FOG: crate::scene::Fog = crate::scene::Fog {
    start: 150.0,
    end: 2400.0,
    color: [195, 200, 220],
};
/// The clouds' shadow map: its texels a side, how far from the eye it reaches each way, meters, and
/// the sun's height, degrees, over which the shadows come in, a lower sun's lying past its reach.
const CLOUD_MAP_SIZE: u32 = 1024;
const CLOUD_MAP_REACH: f32 = 12_000.0;
const CLOUD_SHADOW_SUN: (f32, f32) = (8.0, 20.0);

/// The kinds of weather the day groups are named for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weather {
    Clear,
    Sunny,
    Cloudy,
    Rainy,
}

impl Weather {
    /// The weather of a day group by its name; an unknown name is sunny.
    #[must_use]
    pub fn of(day_group: &str) -> Self {
        let name = day_group.trim().to_ascii_lowercase();
        if name.starts_with("rain") || name.starts_with("storm") || name.starts_with("snow") {
            Self::Rainy
        } else if name.starts_with("cloud") || name.starts_with("overcast") {
            Self::Cloudy
        } else if name.starts_with("clear") {
            Self::Clear
        } else {
            Self::Sunny
        }
    }

    /// How brightly the sky of this weather is exposed, against a clear day's.
    #[must_use]
    pub const fn exposure(self) -> f32 {
        match self {
            Self::Clear | Self::Sunny => 1.0,
            Self::Cloudy => 0.8,
            Self::Rainy => 0.65,
        }
    }

    /// How much of the authored dome the physical sky covers by full day: the rest shows
    /// through, so the authored sky's own cast stays, the more so the wetter the day.
    #[must_use]
    pub const fn sky_share(self) -> f32 {
        match self {
            Self::Clear => 0.85,
            Self::Sunny => 0.8,
            Self::Cloudy => 0.65,
            Self::Rainy => 0.5,
        }
    }

    /// The low haze's depth by day over the fog's range: a sunny day's distance stays clear, a
    /// wet day's is thick.
    #[must_use]
    pub const fn haze_depth(self) -> f32 {
        match self {
            Self::Clear => 0.35,
            Self::Sunny => 0.4,
            Self::Cloudy => 0.6,
            Self::Rainy => 0.75,
        }
    }

    /// How grey the sky is, 0 blue to 1 grey.
    #[must_use]
    pub const fn overcast(self) -> f32 {
        match self {
            Self::Clear | Self::Sunny => 0.0,
            Self::Cloudy => 0.45,
            Self::Rainy => 0.7,
        }
    }

    /// The air's scattering, as factors on a clear day's: its haze (Mie) and its air (Rayleigh).
    #[must_use]
    pub const fn air(self) -> (f32, f32) {
        match self {
            Self::Clear => (0.6, 1.0),
            Self::Sunny => (1.0, 1.0),
            Self::Cloudy => (5.0, 0.85),
            Self::Rainy => (9.0, 0.75),
        }
    }

    /// The air of this weather, and how the sky is exposed for it, as the shared sky takes it.
    #[must_use]
    pub const fn sky_air(self) -> Air {
        let (mie, rayleigh) = self.air();
        Air {
            mie,
            rayleigh,
            overcast: self.overcast(),
            exposure: self.exposure(),
        }
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The sun's elevation, degrees, from its direction toward it.
fn elevation(sun: Vec3) -> f32 {
    math::asinf(sun.normalize_or(Vec3::Z).z.clamp(-1.0, 1.0)).to_degrees()
}

/// Whether a sky object is the authored dome: every day group draws its dome first, always
/// present, with no property bits.
#[must_use]
pub fn is_dome(index: usize, o: &SkyObject) -> bool {
    index == 0 && o.properties == 0
}

/// How much of the day it is, 0 night to 1 day: the sun's elevation shapes dawn and dusk, and
/// the dome's own brightness says when the authored day is night (retail keeps a low sun through
/// the night; a world that tints its sky may keep the sun up all night and darken the dome).
#[must_use]
pub fn day_weight(frame: &FrameDelta) -> f32 {
    let sun = smoothstep(-4.0, 6.0, elevation(frame.light.sun));
    sun * dome_day(frame)
}

/// How much of the day the dome says it is, 0 night to 1 day: 1 with no dome, or one whose
/// brightness is left as it is; else its brightness, which a world's tint for it darkens by the
/// tint's own brightness and opacity.
fn dome_day(frame: &FrameDelta) -> f32 {
    let Some(o) = frame.sky.first().filter(|o| is_dome(0, o)) else {
        return 1.0;
    };
    let own = o
        .material
        .and_then(|m| (m.luminosity >= 0.0).then_some(m.luminosity));
    match o.tint {
        None => own.map_or(1.0, |l| smoothstep(0.12, 0.40, l)),
        Some(t) => {
            let opacity = t[3] * (1.0 - o.material.map_or(0.0, |m| m.translucency));
            let tinted = 0.2126 * t[0] + 0.7152 * t[1] + 0.0722 * t[2];
            smoothstep(0.12, 0.40, own.unwrap_or(1.0) * tinted * opacity)
        }
    }
}

/// How much of the night a world's tint for the dome says it is, 0 to 1: 0 with no tint, as for
/// every retail world, whose night the sun's elevation tells.
#[must_use]
pub fn tinted_night(frame: &FrameDelta) -> f32 {
    match frame.sky.first().filter(|o| is_dome(0, o)) {
        Some(o) if o.tint.is_some() => 1.0 - dome_day(frame),
        _ => 0.0,
    }
}

/// How far into the low sun of dawn or dusk the day is: 1 with the sun 4 degrees up or lower, 0
/// with it 18 degrees up or higher.
#[must_use]
pub fn twilight(frame: &FrameDelta) -> f32 {
    dereth_gfx_passes::sky::twilight(elevation(frame.light.sun))
}

/// An sRGB-encoded colour's bytes in linear light.
#[must_use]
pub fn srgb_bytes_to_linear(c: [u8; 3]) -> Vec3 {
    let f = |b: u8| {
        let c = f32::from(b) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            math::powf((c + 0.055) / 1.055, 2.4)
        }
    };
    Vec3::new(f(c[0]), f(c[1]), f(c[2]))
}

/// The sun's illuminance as the sky is exposed for: the weather's exposure, tinted toward the
/// sun's colour, the more so in the low sun.
#[must_use]
pub fn sun_illuminance(frame: &FrameDelta, weather: Weather) -> Vec3 {
    dereth_gfx_passes::sky::sun_illuminance(
        srgb_bytes_to_linear(frame.light.sun_color),
        twilight(frame),
        weather.exposure(),
    )
}

/// The direction in the frame's space through each point of the screen: the inverse of the
/// projection times the view's rotation alone.
#[must_use]
pub fn ray_from_ndc(camera: &Camera) -> Mat4 {
    dereth_gfx_passes::sky::ray_from_ndc(camera.view, camera.projection)
}

/// How much of a world's tinted dome the physical sky covers by day, against an untinted one's: the
/// world's own colors are its sky, with a little of the remaster's air over them.
const TINTED_DOME_COVER: f32 = 0.2;

/// How much of the authored dome the physical sky covers: the weather's share of the day, and of a
/// dome a world tints only [`TINTED_DOME_COVER`] of that.
#[must_use]
pub fn dome_cover(frame: &FrameDelta, day: f32, weather: Weather) -> f32 {
    let cover = day * weather.sky_share();
    match frame.sky.first().filter(|o| is_dome(0, o)) {
        Some(o) if o.tint.is_some() => cover * TINTED_DOME_COVER,
        _ => cover,
    }
}

/// What the shared sky is drawn from for `frame`: its weather's air, the authored dome covered by
/// the weather's share of the day ([`dome_cover`]), the fog the frame's intent gives, and the veil
/// a world's sky tints lay over the sky.
#[must_use]
pub fn sky_light(frame: &FrameDelta, extent: (u32, u32), linear: bool) -> SkyLight {
    let cam = &frame.camera;
    let weather = Weather::of(&frame.day_group);
    let day = day_weight(frame);
    SkyLight {
        view: cam.view,
        projection: cam.projection,
        eye: cam.eye,
        extent,
        sun: frame.light.sun,
        sun_color: srgb_bytes_to_linear(frame.light.sun_color),
        twilight: twilight(frame),
        air: weather.sky_air(),
        day,
        cover: dome_cover(frame, day, weather),
        fog: frame
            .light
            .fog
            .map(|f| (f.end, srgb_bytes_to_linear(f.color))),
        linear,
        sky_veil: frame.sky_veil.clamp(0.0, 1.0),
    }
}

/// The constant rows every sky shader reads, for `frame`.
#[must_use]
pub fn constants(frame: &FrameDelta, extent: (u32, u32), linear: bool) -> Vec<u8> {
    dereth_gfx_passes::sky::rows(&sky_light(frame, extent, linear))
}

/// Where the clouds' shadow map lies and what it is read from, for a frame whose clouds shade the
/// land.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloudMap {
    /// Its center in the frame's space, on the world's grid of its texels, so the shadows hold still
    /// on the land as the eye moves.
    pub center: glam::Vec2,
    /// The height of the clouds' base in the frame's space.
    pub base: f32,
    /// How much of the sun the shadows take.
    pub strength: f32,
    /// Retail's picture's coordinates over the frame's meters, as high as the clouds lie.
    pub laying: [f32; 4],
    /// How far the picture has drifted, and where the frame's origin lies in the world, within a
    /// period of the picture.
    pub drift: [f32; 4],
    /// How much of the sky they cover and how thick they are.
    pub cover: f32,
    pub depth: f32,
    /// How much of them retail's hours leave showing.
    pub showing: f32,
    /// The sky object they are read from.
    pub gfx: u32,
}

/// The clouds' shadow map for `frame`: none with no deck, no clouds, or the sun too low.
#[must_use]
pub fn cloud_map(frame: &FrameDelta) -> Option<CloudMap> {
    let drawn = frame.drawn.as_ref()?;
    let knobs = drawn.knobs.clouds?;
    let (o, deck) = frame
        .sky
        .iter()
        .enumerate()
        .filter(|(i, o)| !is_dome(*i, o) && o.properties & 4 == 0)
        .find_map(|(_, o)| Some((o, o.deck?)))?;
    let rise = ((elevation(frame.light.sun) - CLOUD_SHADOW_SUN.0)
        / (CLOUD_SHADOW_SUN.1 - CLOUD_SHADOW_SUN.0))
        .clamp(0.0, 1.0);
    let strength = knobs.shadows * rise * rise * (3.0 - 2.0 * rise);
    if strength <= 0.0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)] // a texture's size
    let texel = 2.0 * CLOUD_MAP_REACH / CLOUD_MAP_SIZE as f32;
    let eye = frame.camera.eye;
    let world = glam::Vec2::new(eye.x, eye.y) + drawn.global;
    let k = knobs.height / deck.height.max(50.0) * knobs.scale.max(1e-3);
    let [a, b, c, e] = deck.laying;
    let laying = [a, b / k, c, e / k];
    let wrap = |v: f32, period: f32| v.rem_euclid(period);
    Some(CloudMap {
        center: (world / texel).round() * texel - drawn.global,
        base: eye.z + knobs.height,
        strength,
        laying,
        drift: [
            wrap(o.uv_offset[0], 1.0),
            wrap(o.uv_offset[1], 1.0),
            wrap(drawn.global.x, 1.0 / laying[1].abs().max(1e-9)),
            wrap(drawn.global.y, 1.0 / laying[3].abs().max(1e-9)),
        ],
        cover: knobs.cover,
        depth: knobs.depth,
        showing: o
            .material
            .map_or(1.0, |m| (1.0 - m.translucency).clamp(0.0, 1.0)),
        gfx: o.gfx,
    })
}

/// How far round the eye the low fog looks for the lowest ground, metres.
const LOW_FOG_REACH: f32 = 400.0;

/// The lowest ground of the blocks within [`LOW_FOG_REACH`] of `frame`'s eye, the eye's own height
/// when there is none: what the low fog lies over.
#[must_use]
pub fn lowest_ground(scene: &super::scene::GpuScene, frame: &FrameDelta) -> f32 {
    let eye = frame.camera.eye;
    scene
        .ground
        .iter()
        .filter(|(id, _)| {
            #[allow(clippy::cast_precision_loss)] // a few hundred blocks
            let (x, y) = (
                (i32::from(*id >> 8) - frame.origin[0]) as f32 * 192.0 + 96.0,
                (i32::from(*id & 0xFF) - frame.origin[1]) as f32 * 192.0 + 96.0,
            );
            (x - eye.x).abs() < LOW_FOG_REACH + 96.0 && (y - eye.y).abs() < LOW_FOG_REACH + 96.0
        })
        .map(|(_, g)| g.z[0])
        .reduce(f32::min)
        .unwrap_or(eye.z)
}

/// The low fog's row of the sky's constants: x its extinction per metre where it lies, y how many
/// metres up it thins by e, z the height it lies over, w 1 while it is drawn. A dry day's lies
/// thin and shallow; a wet one's thick and deep; dawn and dusk gather it in the low ground, and the
/// night keeps some.
#[must_use]
pub fn low_fog_row(frame: &FrameDelta, base: f32) -> Vec4 {
    let (extinction, height) = match Weather::of(&frame.day_group) {
        Weather::Clear => (0.0005, 14.0),
        Weather::Sunny => (0.0007, 18.0),
        Weather::Cloudy => (0.0009, 22.0),
        Weather::Rainy => (0.0011, 26.0),
    };
    let day = day_weight(frame);
    let gathered = 1.0 + 1.6 * twilight(frame) * day + 0.4 * (1.0 - day);
    Vec4::new(extinction * gathered, height, base, 1.0)
}

/// The rows the air and the clouds' shadows add to the sky's constants, for `frame`: the clouds'
/// shadow map at `map`, by its index in the table, when they shade the land.
#[must_use]
#[allow(clippy::cast_precision_loss)] // a texture's size
fn air_rows(frame: &FrameDelta, map: Option<(&CloudMap, u32)>) -> [Vec4; 9] {
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let weather = Weather::of(&frame.day_group);
    let day = day_weight(frame);
    let fog = frame.light.fog.unwrap_or(CLEAR_DAY_FOG);
    let start = fog.start.max(HAZE_NEAR);
    let range = (fog.end - start).max(50.0);
    let mut extinction = lerp(NIGHT_HAZE_DEPTH, weather.haze_depth(), day)
        / (range - 0.5 * HAZE_SOFT_START).max(25.0);
    let mut reach = range.max(0.5 * HAZE_SOFT_START + 25.0) - 0.5 * HAZE_SOFT_START;
    let eye = frame.camera.eye;
    let mut land = Vec4::ZERO;
    // Ground drawn to a horizon past the fog's end takes the haze's depth over its own length, which
    // the haze would otherwise wash out long before it, and ends there.
    if let Some(drawn) = frame.drawn.as_ref() {
        if let Some((_, _, _, horizon)) = drawn.knobs.far {
            let far = (horizon * FAR_HAZE_REACH).max(reach);
            extinction = extinction * reach * drawn.knobs.haze.max(0.0) / far;
            reach = far;
            land = Vec4::new(
                eye.x - horizon,
                eye.y - horizon,
                eye.x + horizon,
                eye.y + horizon,
            );
        }
    }
    let (cloud_map, cloud_shade) = map.map_or((Vec4::ZERO, Vec4::ZERO), |(m, index)| {
        (
            Vec4::new(m.center.x, m.center.y, CLOUD_MAP_REACH, m.base),
            Vec4::new(
                m.strength,
                f32::from_bits(index),
                CLOUD_MAP_SIZE as f32,
                0.0,
            ),
        )
    });
    [
        srgb_bytes_to_linear(fog.color).extend(extinction),
        Vec4::new(start, HAZE_HEIGHT_SCALE, 0.0, HAZE_GLOW * day),
        land,
        Vec4::new(day, AERIAL_THICKNESS, 1.0, EDGE_FADE_START),
        Vec4::new(HAZE_DENSITY.0, HAZE_DENSITY.1, 0.0, HAZE_GLOW_REACH),
        Vec4::new(
            PHYSICAL_HAZE_SHARE * day,
            EDGE_FADE_SHARE,
            0.0,
            HAZE_SOFT_START,
        ),
        Vec4::new(
            HAZE_BLUE * day * (1.0 - 0.8 * weather.overcast()),
            HAZE_CURVE,
            reach,
            0.0,
        ),
        cloud_map,
        cloud_shade,
    ]
}

/// The sky's own pipelines, beside the shared sky's.
#[derive(Debug, Clone, Copy)]
struct Pipelines {
    fog: Pipeline,
    /// The air over the land, into the post passes' linear target; and the clouds' shadow map.
    air: Pipeline,
    cloud_shadow: Pipeline,
}

/// The sky's resources and state.
#[derive(Debug)]
pub struct SkyPass {
    pub settings: SkySettings,
    /// The shared sky: its tables, the physical sky and the veil, and how many times its tables
    /// were drawn.
    pub shared: Sky,
    pipelines: Pipelines,
    fog_constants: PerFrame,
    fog_volume: Option<(dereth_gfx::Buffer, u32)>,
    /// The copy of the world the air reads, with its index and size.
    air_copy: Option<AirCopy>,
    /// The clouds' shadow map, and the constants it is worked out from.
    cloud_shadow: Option<(Texture, u32)>,
    cloud_constants: PerFrame,
}

/// What the sky draws this frame.
#[derive(Debug, Clone)]
pub struct SkyPlan {
    shared: dereth_gfx_passes::sky::SkyPlan,
    pipelines: Pipelines,
    /// The air over the land, with an art pack.
    air: Option<AirPlan>,
}

/// What the air and the clouds' shadows draw this frame.
#[derive(Debug, Clone, Copy)]
struct AirPlan {
    copy: (Texture, u32),
    /// The clouds' shadow map, its constants, retail's picture and the sampler it is read with,
    /// by their indices in the table.
    clouds: Option<((Texture, u32), [u32; 3])>,
}

/// The low fog: what it lies over and what lights it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LowFog {
    /// The lowest ground round the eye: the fog is thicker over ground near it.
    pub base: f32,
    /// The frame's origin, world meters; the landscape heights' index in the table; and the sun's
    /// shadow cascades' constants (`NONE`: the sun reaches all of it).
    pub global: Vec2,
    pub heights: u32,
    pub cascades: u32,
}

/// The air's copy of the world, its index in the table, its size and the memory it shares.
type AirCopy = (Texture, u32, (u32, u32), Option<dereth_gfx::SharedMemory>);

/// What a frame draws the air with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AirAsk {
    /// The low fog, when it is drawn: what it lies over and what lights it.
    pub low_fog: Option<LowFog>,
    /// The scene's colors' size.
    pub size: (u32, u32),
    /// The memory the air's copy of the world shares: made whole just before the air reads it,
    /// it may share ([`dereth_gfx_passes::gbuffer::Targets::shared`]).
    pub shared: Option<dereth_gfx::SharedMemory>,
    /// Retail's cloud picture, with the clouds' shadow map's place for it, and the sampler that
    /// repeats it, by their indices in the table: none when the clouds do not shade the land.
    pub clouds: Option<(CloudMap, u32, u32)>,
    /// The levels the shadow map's shader lays on the picture's samples itself: the sampler's
    /// bias where the device's samplers take none of their own, else 0.
    pub picture_bias: f32,
}

fn shader(e: Entry) -> Shader<'static> {
    Shader {
        spirv: spirv(e),
        dxil: e.dxil_bytes(),
        entry: e.name(),
    }
}

fn words(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|x| x.to_le_bytes()).collect()
}

impl SkyPass {
    /// The sky's atmosphere, off, its pipelines made now; the sky is drawn into targets of
    /// `color`, or of `linear` when the post passes run.
    ///
    /// # Errors
    /// What the device refuses.
    pub fn new(d: &mut Device, color: Format, linear: Format) -> Result<Self, dereth_gfx::Error> {
        let shared = Sky::new(d, color, linear)?;
        let pipelines = Pipelines {
            fog: d.create_compute_pipeline(&dereth_gfx::ComputeDesc {
                label: "remaster fog volume",
                shader: shader(Entry::FogVolumeCsMain),
            })?,
            air: d.create_graphics_pipeline(&GraphicsDesc {
                label: "remaster air",
                vertex: dereth_gfx_passes::shaders::fullscreen(),
                fragment: Some(shader(Entry::AirFsAir)),
                color: &[ColorTarget {
                    format: linear,
                    blend: None,
                    write_alpha: true,
                }],
                depth: None,
                cull: Cull::None,
            })?,
            cloud_shadow: d.create_graphics_pipeline(&GraphicsDesc {
                label: "remaster cloud shadow",
                vertex: dereth_gfx_passes::shaders::fullscreen(),
                fragment: Some(shader(Entry::CloudShadowFsMain)),
                color: &[ColorTarget {
                    format: Format::R8Unorm,
                    blend: None,
                    write_alpha: true,
                }],
                depth: None,
                cull: Cull::None,
            })?,
        };
        Ok(Self {
            settings: SkySettings::default(),
            shared,
            pipelines,
            fog_constants: PerFrame::new(d, "remaster fog constants", 80, Default::default())?,
            air_copy: None,
            cloud_shadow: None,
            cloud_constants: PerFrame::new(d, "remaster cloud constants", 64, Default::default())?,
            fog_volume: None,
        })
    }

    /// The sky's constants the frame was drawn with.
    #[must_use]
    pub(crate) fn rows(&self) -> &[u8] {
        self.shared.rows()
    }

    /// Work out the frame's fog volume, when the fog is drawn from one and the frame has fog:
    /// its constants written. `cascades` is the shadows' cascades' constants and maps, when they
    /// are drawn, for the shafts.
    ///
    /// # Errors
    /// What the device refuses.
    #[allow(clippy::cast_precision_loss)] // the grid's sizes
    pub(crate) fn prepare_fog(
        &mut self,
        d: &mut Device,
        frame: &FrameDelta,
        cascades: Option<(u32, Vec<Texture>)>,
    ) -> Result<Option<FogPlan>, dereth_gfx::Error> {
        let Some(f) = frame.light.fog.filter(|_| self.settings.fog) else {
            return Ok(None);
        };
        let (gw, gh, gd) = FOG_GRID;
        let (volume, index) = match self.fog_volume {
            Some(v) => v,
            None => {
                let b = d.create_buffer(&dereth_gfx::BufferDesc {
                    label: "remaster fog volume",
                    size: u64::from(gw * gh * gd) * 16,
                    usage: dereth_gfx::BufferUsage::STORAGE,
                    location: dereth_gfx::Location::Gpu,
                })?;
                let v = (b, d.bind_buffer(b)?);
                self.fog_volume = Some(v);
                v
            }
        };
        let sun = frame.light.sun_color.map(|b| f32::from(b) / 255.0);
        let bright = frame.light.sun.length().min(1.0);
        let shadow = cascades.as_ref().map_or(NONE, |(i, _)| *i);
        let mut rows = Vec::with_capacity(80);
        for v in [
            [
                FOG_NEAR,
                f.end.max(FOG_NEAR * 2.0)
                    * if self.settings.far_keep > 0.0 {
                        FAR_SPAN
                    } else {
                        1.0
                    },
                gd as f32,
                self.settings.glow.max(0.0),
            ],
            [sun[0] * bright, sun[1] * bright, sun[2] * bright, FOG_G],
            [gw as f32, gh as f32, f32::from_bits(shadow), 1.0],
            [self.settings.far_keep.clamp(0.0, 1.0), f.end, 0.0, 0.0],
            [self.settings.air.max(0.0), AIR_LOW_SUN, AIR_IN_SHADE, 0.0],
        ] {
            for x in v {
                rows.extend_from_slice(&x.to_le_bytes());
            }
        }
        self.fog_constants.write(d, &rows)?;
        Ok(Some(FogPlan {
            pipeline: self.pipelines.fog,
            constants: self.fog_constants.index,
            volume,
            volume_index: index,
            maps: cascades.map(|(_, m)| m).unwrap_or_default(),
        }))
    }

    /// Work out the frame's sky: its constants written, and which tables are drawn again.
    /// `post` is whether the post passes run (the scene is then drawn into their target),
    /// `linear` whether the frame's colors are linear, and `air` what the air is drawn with, when
    /// it is.
    ///
    /// # Errors
    /// What the device refuses.
    #[allow(clippy::cast_possible_truncation)] // tenths of a degree and five-metre steps
    pub(crate) fn prepare(
        &mut self,
        d: &mut Device,
        frame: &FrameDelta,
        extent: (u32, u32),
        post: bool,
        linear: bool,
        air: Option<AirAsk>,
    ) -> Result<Option<SkyPlan>, dereth_gfx::Error> {
        if !self.settings.atmosphere || frame.sky.is_empty() || !frame.landscape {
            return Ok(None);
        }
        // The tables are made before the air's pictures, as they always were.
        self.shared.tables(d)?;
        let mut more = Vec::new();
        let air = match air {
            Some(ask) => Some(self.prepare_air(d, frame, ask, &mut more)?),
            None => {
                // The rows the shaders read to know the air is not drawn.
                more.resize(9 * 16, 0);
                None
            }
        };
        let shared = self
            .shared
            .prepare(d, &sky_light(frame, extent, linear), &more, post)?;
        Ok(Some(SkyPlan {
            shared,
            pipelines: self.pipelines,
            air,
        }))
    }

    /// The air's copy of the world and the clouds' shadow map, made as they are wanted, and the
    /// rows they add to the sky's constants.
    #[allow(clippy::cast_precision_loss)] // a texture's size
    fn prepare_air(
        &mut self,
        d: &mut Device,
        frame: &FrameDelta,
        ask: AirAsk,
        rows: &mut Vec<u8>,
    ) -> Result<AirPlan, dereth_gfx::Error> {
        let copy = match self.air_copy {
            Some(c) if (c.2, c.3) == (ask.size, ask.shared) => c,
            old => {
                if let Some(c) = old {
                    d.destroy_texture(c.0);
                }
                let format = super::post::scene_format(d);
                let desc = TextureDesc {
                    label: "remaster air copy",
                    width: ask.size.0,
                    height: ask.size.1,
                    mips: 1,
                    format,
                    usage: TextureUsage::SAMPLED | TextureUsage::TRANSFER_DST,
                };
                let texture = match ask.shared {
                    Some(m) => d.create_texture_in(&desc, m)?,
                    None => d.create_texture(&desc)?,
                };
                let c = (texture, d.bind_texture(texture)?, ask.size, ask.shared);
                self.air_copy = Some(c);
                c
            }
        };
        let clouds = match ask.clouds {
            Some((map, picture, sampler)) => {
                let target = match self.cloud_shadow {
                    Some(t) => t,
                    None => {
                        let t = d.create_texture(&TextureDesc {
                            label: "remaster cloud shadow",
                            width: CLOUD_MAP_SIZE,
                            height: CLOUD_MAP_SIZE,
                            mips: 1,
                            format: Format::R8Unorm,
                            usage: TextureUsage::COLOR_TARGET | TextureUsage::SAMPLED,
                        })?;
                        let t = (t, d.bind_texture(t)?);
                        self.cloud_shadow = Some(t);
                        t
                    }
                };
                let mut bytes = Vec::with_capacity(64);
                for v in [
                    map.laying,
                    map.drift,
                    [map.cover, map.depth, map.showing, CLOUD_MAP_SIZE as f32],
                    [ask.picture_bias, 0.0, 0.0, 0.0],
                ] {
                    for x in v {
                        bytes.extend_from_slice(&x.to_le_bytes());
                    }
                }
                self.cloud_constants.write(d, &bytes)?;
                Some((map, target, [self.cloud_constants.index, picture, sampler]))
            }
            None => None,
        };
        let mut air = air_rows(frame, clouds.as_ref().map(|(m, t, _)| (m, t.1))).to_vec();
        air.push(
            ask.low_fog
                .map_or(Vec4::ZERO, |f| low_fog_row(frame, f.base)),
        );
        air.push(ask.low_fog.map_or(Vec4::ZERO, |f| {
            Vec4::new(
                f.global.x,
                f.global.y,
                f32::from_bits(f.heights),
                f32::from_bits(f.cascades),
            )
        }));
        for v in air {
            for f in v.to_array() {
                rows.extend_from_slice(&f.to_le_bytes());
            }
        }
        Ok(AirPlan {
            copy: (copy.0, copy.1),
            clouds: clouds.map(|(_, t, w)| (t, w)),
        })
    }
}

impl SkyPlan {
    /// Draw the tables that changed.
    ///
    /// # Errors
    /// What the layer refuses.
    pub(crate) fn record_tables(&self, r: &mut Recorder<'_>) -> Result<(), dereth_gfx::Error> {
        self.shared.record_tables(r)
    }

    /// Whether the air is drawn over the land this frame.
    #[must_use]
    pub fn air(&self) -> bool {
        self.air.is_some()
    }

    /// The sky's constants, when they lay the clouds' shadows, and the map, for the resolve.
    #[must_use]
    pub fn cloud_shadows(&self) -> Option<(u32, Texture)> {
        self.air
            .and_then(|a| a.clouds)
            .map(|(map, _)| (self.shared.constants(), map.0))
    }

    /// Work out the clouds' shadow map, when they shade the land.
    ///
    /// # Errors
    /// What the layer refuses.
    pub(crate) fn record_cloud_shadow(
        &self,
        r: &mut Recorder<'_>,
    ) -> Result<(), dereth_gfx::Error> {
        let Some((map, [clouds, picture, sampler])) = self.air.and_then(|a| a.clouds) else {
            return Ok(());
        };
        r.timestamp("cloud shadow");
        r.raster(
            &RasterPass {
                name: "cloud shadow",
                color: &[ColorAttachment {
                    texture: map.0,
                    load: Load::Discard,
                }],
                depth: None,
                touches: &[],
                area: Some(Rect {
                    x: 0,
                    y: 0,
                    width: CLOUD_MAP_SIZE,
                    height: CLOUD_MAP_SIZE,
                }),
            },
            |d| {
                d.set_pipeline(self.pipelines.cloud_shadow)?;
                d.push(
                    0,
                    &words(&[self.shared.constants(), clouds, picture, sampler]),
                )?;
                d.draw(3, 1, 0, 0);
                Ok(())
            },
        )
    }

    /// Draw the air over what the scene's colors hold, by the depth `depth`. `frame` is the frame's
    /// constants' index.
    ///
    /// # Errors
    /// What the layer refuses.
    pub(crate) fn record_air(
        &self,
        r: &mut Recorder<'_>,
        t: &super::Targets,
        frame: u32,
        depth: (Texture, u32),
        reads: &[dereth_gfx::Touch],
    ) -> Result<(), dereth_gfx::Error> {
        let Some(air) = self.air else {
            return Ok(());
        };
        let ([constants, view, sampler], table) = self.shared.view_inputs();
        let mut touches = vec![
            dereth_gfx::Touch::Texture(air.copy.0, dereth_gfx::Use::Sampled),
            dereth_gfx::Touch::Texture(depth.0, dereth_gfx::Use::Sampled),
            dereth_gfx::Touch::Texture(t.material, dereth_gfx::Use::Sampled),
            dereth_gfx::Touch::Texture(table, dereth_gfx::Use::Sampled),
        ];
        touches.extend_from_slice(reads);
        r.timestamp("air");
        r.copy_texture(t.color, air.copy.0)?;
        r.raster(
            &RasterPass {
                name: "air",
                color: &[ColorAttachment {
                    texture: t.color,
                    load: Load::Discard,
                }],
                depth: None,
                touches: &touches,
                area: Some(Rect {
                    x: 0,
                    y: 0,
                    width: t.width,
                    height: t.height,
                }),
            },
            |d| {
                d.set_pipeline(self.pipelines.air)?;
                d.push(
                    0,
                    &words(&[
                        frame, constants, view, sampler, air.copy.1, depth.1, t.index[3],
                    ]),
                )?;
                d.draw(3, 1, 0, 0);
                Ok(())
            },
        )
    }

    /// What the sky pass touches of the sky's: the sky-view table.
    #[must_use]
    pub fn view_table(&self) -> Texture {
        self.shared.view_table()
    }

    /// What another pass reads to find the sky's own light any way it looks: the sky's
    /// constants, its sky-view table and the sampler it is read with, by their indices in the
    /// table, and the table itself.
    #[must_use]
    pub(crate) fn view_inputs(&self) -> ([u32; 3], Texture) {
        self.shared.view_inputs()
    }

    /// Draw the physical sky over what is drawn, in the sky pass.
    ///
    /// # Errors
    /// What the layer refuses.
    pub(crate) fn draw_sky(&self, d: &mut Draw<'_>) -> Result<(), dereth_gfx::Error> {
        self.shared.draw_sky(d)
    }

    /// Draw the veil over the horizon, in the sky pass, last.
    ///
    /// # Errors
    /// What the layer refuses.
    pub(crate) fn draw_veil(&self, d: &mut Draw<'_>) -> Result<(), dereth_gfx::Error> {
        self.shared.draw_veil(d)
    }

    /// Draw the physical sky, then (`veil`) the veil, seen as the sky's constants `constants`
    /// say: for a view of the sky other than the frame's own.
    pub(crate) fn draw_seen(
        &self,
        d: &mut Draw<'_>,
        constants: u32,
        veil: bool,
    ) -> Result<(), dereth_gfx::Error> {
        self.shared.draw_seen(d, constants, veil)
    }
}

/// The frame's fog volume.
#[derive(Debug, Clone)]
pub struct FogPlan {
    pipeline: Pipeline,
    /// The fog's constants and its volume, by their index in the table.
    pub constants: u32,
    pub volume: dereth_gfx::Buffer,
    pub volume_index: u32,
    maps: Vec<Texture>,
}

impl FogPlan {
    /// Fill the volume, down every column of slices. `frame` is the frame's constants.
    ///
    /// # Errors
    /// What the layer refuses.
    pub(crate) fn record(&self, r: &mut Recorder<'_>, frame: u32) -> Result<(), dereth_gfx::Error> {
        let mut touches = vec![dereth_gfx::Touch::Buffer(
            self.volume,
            dereth_gfx::Use::StorageWrite,
        )];
        touches.extend(
            self.maps
                .iter()
                .map(|m| dereth_gfx::Touch::Texture(*m, dereth_gfx::Use::Sampled)),
        );
        r.timestamp("fog volume");
        r.compute(&touches, |c| {
            c.set_pipeline(self.pipeline)?;
            c.push(0, &words(&[frame, self.constants, self.volume_index]))?;
            c.dispatch(FOG_GRID.0.div_ceil(8), FOG_GRID.1.div_ceil(8), 1);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental)
    use super::*;

    /// A day group's name says its weather; the wetter the day, the more of the authored sky stays.
    #[test]
    fn the_wetter_the_day_the_more_of_the_authored_sky_stays() {
        assert_eq!(Weather::of("Sunny"), Weather::Sunny);
        assert_eq!(Weather::of(" rainy 2"), Weather::Rainy);
        assert_eq!(Weather::of("Cloudy"), Weather::Cloudy);
        assert_eq!(Weather::of("Clear"), Weather::Clear);
        assert_eq!(Weather::of("anything"), Weather::Sunny);
        assert!(Weather::Rainy.sky_share() < Weather::Cloudy.sky_share());
        assert!(Weather::Cloudy.sky_share() < Weather::Sunny.sky_share());
    }

    fn with_deck(sun: Vec3) -> FrameDelta {
        let mut f = FrameDelta::default();
        f.light.sun = sun;
        f.camera.eye = Vec3::new(10.0, 20.0, 30.0);
        let knobs = crate::scene::DrawnKnobs {
            clouds: Some(crate::scene::DrawnClouds {
                cover: 1.0,
                height: 1500.0,
                depth: 900.0,
                scale: 1.0,
                shadows: 0.5,
            }),
            ..crate::scene::DrawnKnobs::default()
        };
        f.drawn = Some(crate::scene::DrawnGround {
            global: glam::Vec2::new(5000.0, 7000.0),
            knobs,
            ..crate::scene::DrawnGround::default()
        });
        for (gfx, deck) in [
            (1, None),
            (
                2,
                Some(crate::scene::SkyDeck {
                    laying: [0.0, 0.001, 0.0, 0.001],
                    height: 750.0,
                }),
            ),
        ] {
            f.sky.push(SkyObject {
                gfx,
                properties: 0,
                frame: Mat4::IDENTITY,
                before: true,
                after: false,
                material: None,
                uv_offset: [1.25, -0.25],
                fogged: false,
                deck,
                tint: None,
            });
        }
        f
    }

    /// The clouds' shadows come from the deck, laid as large as retail shows it at the clouds'
    /// height, the map's center on the world's grid of its texels.
    #[test]
    fn the_clouds_shadow_map_lies_on_the_worlds_grid_under_the_deck() {
        let f = with_deck(Vec3::new(0.3, 0.0, 0.9));
        let m = cloud_map(&f).expect("a high sun casts them");
        assert_eq!(m.gfx, 2);
        assert!((m.laying[1] - 0.0005).abs() < 1e-7, "{:?}", m.laying);
        assert!((m.strength - 0.5).abs() < 1e-6);
        assert!((m.base - 1530.0).abs() < 1e-3);
        assert!((m.drift[0] - 0.25).abs() < 1e-6 && (m.drift[1] - 0.75).abs() < 1e-6);
        let texel = 2.0 * CLOUD_MAP_REACH / 1024.0;
        let on_grid = (m.center.x + 5000.0) / texel;
        assert!((on_grid - on_grid.round()).abs() < 1e-2, "{on_grid}");
        assert!((m.center.x - 10.0).abs() <= texel, "{:?}", m.center);
    }

    /// A low sun's shadows would lie past the map's reach; with no deck nothing casts them.
    #[test]
    fn a_low_sun_or_no_deck_casts_no_clouds_shadow() {
        assert!(cloud_map(&with_deck(Vec3::new(1.0, 0.0, 0.1))).is_none());
        let mut f = with_deck(Vec3::new(0.3, 0.0, 0.9));
        f.sky.truncate(1);
        assert!(cloud_map(&f).is_none());
    }

    /// Over ground drawn to a far horizon the haze takes its depth over that length, not the fog's,
    /// so land short of the horizon stays clear.
    #[test]
    fn the_haze_reaches_its_depth_at_the_far_grounds_horizon() {
        let mut f = FrameDelta::default();
        f.light.sun = Vec3::new(0.3, 0.0, 0.9);
        f.day_group = "Sunny".to_owned();
        let near = air_rows(&f, None);
        assert_eq!(near[2], Vec4::ZERO, "no land's end with no far ground");
        f.drawn = Some(crate::scene::DrawnGround {
            knobs: crate::scene::DrawnKnobs {
                far: Some((1.0, 1.5, 96.0, 30_000.0)),
                ..crate::scene::DrawnKnobs::default()
            },
            ..crate::scene::DrawnGround::default()
        });
        let far = air_rows(&f, None);
        assert!((far[6].z - 25_500.0).abs() < 1e-2, "{}", far[6].z);
        assert!(
            (far[0].w * far[6].z - near[0].w * near[6].z).abs() < 1e-4,
            "the same depth, over its own length"
        );
    }

    /// The low fog lies thicker and deeper on a wet day than a dry one, gathers in the low sun of
    /// dawn and dusk, and lies over the height it is given.
    #[test]
    fn the_low_fog_is_thicker_on_wet_days_and_at_dawn_and_dusk() {
        let mut f = FrameDelta::default();
        f.light.sun = Vec3::new(0.3, 0.0, 0.9);
        f.day_group = "Sunny".to_owned();
        let dry = low_fog_row(&f, 12.0);
        f.day_group = "Rainy".to_owned();
        let wet = low_fog_row(&f, 12.0);
        assert!(wet.x > dry.x && wet.y > dry.y, "{dry} {wet}");
        assert_eq!(dry.z, 12.0);
        assert_eq!(dry.w, 1.0);
        f.day_group = "Sunny".to_owned();
        f.light.sun = Vec3::new(1.0, 0.0, 0.1);
        let dawn = low_fog_row(&f, 12.0);
        assert!(dawn.x > dry.x, "{dry} {dawn}");
    }

    /// A sun under the horizon is night, and a dome whose authored brightness is low is night
    /// whatever the sun; a high sun over a bright dome is full day.
    #[test]
    fn night_is_a_low_sun_or_a_dark_dome() {
        let mut f = FrameDelta::default();
        f.light.sun = Vec3::new(0.3, 0.0, 0.9);
        assert!((day_weight(&f) - 1.0).abs() < 1e-6);
        f.light.sun = Vec3::new(1.0, 0.0, -0.2);
        assert!(day_weight(&f) < 1e-6);
        f.light.sun = Vec3::new(0.3, 0.0, 0.9);
        f.sky.push(SkyObject {
            gfx: 1,
            properties: 0,
            frame: Mat4::IDENTITY,
            before: true,
            after: false,
            material: Some(crate::scene::Material {
                translucency: 0.0,
                diffusion: 1.0,
                luminosity: 0.05,
            }),
            uv_offset: [0.0; 2],
            fogged: false,
            deck: None,
            tint: None,
        });
        assert!(day_weight(&f) < 1e-6, "a dark dome");
    }

    /// A world that tints its sky keeps its sun high all night and darkens the dome by the hour:
    /// the day follows the dome's tint, its brightness and its opacity, and the outdoor lamps
    /// light with the night it says. Untinted, the dome's own brightness alone, as before.
    #[test]
    fn a_tinted_dome_says_when_it_is_night_under_a_sun_that_never_sets() {
        let dome = |tint: Option<[f32; 4]>, translucency: f32| SkyObject {
            gfx: 1,
            properties: 0,
            frame: Mat4::IDENTITY,
            before: true,
            after: false,
            material: Some(crate::scene::Material {
                translucency,
                diffusion: 1.0,
                luminosity: 1.0,
            }),
            uv_offset: [0.0; 2],
            fogged: false,
            deck: None,
            tint,
        };
        let at = |o: SkyObject| {
            let mut f = FrameDelta::default();
            // Past the zenith, as a sun that crosses the whole sky and back stands at midnight.
            f.light.sun = Vec3::new(0.0, -0.5, 0.56);
            f.sky.push(o);
            f
        };
        let rgb = |c: u32| {
            let ch = |s: u32| ((c >> s) & 0xFF) as f32 / 255.0;
            [ch(16), ch(8), ch(0), 1.0]
        };
        // Noon's pale blue dome, opaque: day.
        let noon = at(dome(Some(rgb(0x008E_8BCC)), 0.0));
        assert!((day_weight(&noon) - 1.0).abs() < 1e-6);
        assert_eq!(tinted_night(&noon), 0.0);
        // Midnight's dome, near black and wholly clear: night, and the lamps are lit.
        let midnight = at(dome(Some(rgb(0x000E_1426)), 1.0));
        assert!(day_weight(&midnight) < 1e-6);
        assert!((tinted_night(&midnight) - 1.0).abs() < 1e-6);
        assert_eq!(
            crate::render::lamps::night(&midnight.light),
            0.0,
            "the sun alone says day"
        );
        // Dusk's dark violet, half clear: night has nearly come.
        let dusk = at(dome(Some(rgb(0x0036_3F67)), 0.56));
        assert!(day_weight(&dusk) < 0.05, "{}", day_weight(&dusk));
        // With no tint, a bright dome under the same high sun is day, and it says nothing of night.
        let retail = at(dome(None, 1.0));
        assert!((day_weight(&retail) - 1.0).abs() < 1e-6);
        assert_eq!(tinted_night(&retail), 0.0);
    }

    /// A world that tints its dome shows it by day: the physical sky covers a tinted dome only
    /// [`TINTED_DOME_COVER`] as much as an untinted one, and the tints' veil reaches the sky's
    /// constants. Without tints the sky's constants are what they were, the veil's share 0.
    #[test]
    fn a_tinted_dome_shows_through_the_air_and_its_veil_reaches_the_sky() {
        let dome = |tint: Option<[f32; 4]>| SkyObject {
            gfx: 1,
            properties: 0,
            frame: Mat4::IDENTITY,
            before: true,
            after: false,
            material: Some(crate::scene::Material {
                translucency: 0.0,
                diffusion: 1.0,
                luminosity: 1.0,
            }),
            uv_offset: [0.0; 2],
            fogged: false,
            deck: None,
            tint,
        };
        let mut f = FrameDelta {
            day_group: "Clear".into(),
            sky: vec![dome(None)],
            ..FrameDelta::default()
        };
        f.light.sun = Vec3::new(0.3, 0.0, 0.9);
        let plain = sky_light(&f, (64, 48), false);
        assert!((plain.cover - Weather::Clear.sky_share()).abs() < 1e-6);
        assert_eq!(plain.sky_veil, 0.0);
        let rows = constants(&f, (64, 48), false);
        f.sky[0] = dome(Some([0.56, 0.55, 0.8, 1.0]));
        f.sky_veil = 0.5;
        let tinted = sky_light(&f, (64, 48), false);
        assert!((tinted.cover - plain.cover * TINTED_DOME_COVER).abs() < 1e-6);
        assert_eq!(tinted.sky_veil, 0.5);
        // The veil's share is the veil row's last value, and the rows are the untinted frame's
        // otherwise but for the cover.
        let tinted_rows = constants(&f, (64, 48), false);
        let float =
            |b: &[u8], k: usize| f32::from_le_bytes(b[k * 4..k * 4 + 4].try_into().unwrap());
        // After the ray's sixteen floats, row k of the atmosphere's (from 4) is four floats.
        let at = |row: usize, lane: usize| 16 + (row - 4) * 4 + lane;
        let (cover, veil_share) = (at(13, 0), at(15, 3));
        assert_eq!(float(&rows, veil_share), 0.0);
        assert_eq!(float(&tinted_rows, veil_share), 0.5);
        let differing: Vec<usize> = (0..rows.len() / 4)
            .filter(|&k| float(&rows, k) != float(&tinted_rows, k))
            .collect();
        assert_eq!(differing, vec![cover, veil_share]);
    }
}
