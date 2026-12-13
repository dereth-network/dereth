//! The plugins' windows drawn with the client's own graphics device, after the client has drawn
//! its frame and before the frame is shown.
//!
//! - **The device as the host sees it** ([`Device`]): the handful of Direct3D 9 calls the drawing
//!   makes, so a fake device stands in for the client's in a test.
//! - **The client's state is kept.** Everything the device holds is saved before the first change
//!   ([`Device::save`]) and put back after the last draw ([`Device::restore`]); the client keeps
//!   its own copy of what it set, and finds the device as it left it.
//! - **What is drawn** is the widget kit's overlay: textured triangles in batches, each batch with
//!   its own picture and sampling ([`Painter::draw`]). Its pictures are made on the device as the
//!   kit asks for them ([`Painter::sink`]), in memory the device keeps across a reset of its own.
//! - **Nothing is drawn** while the device cannot draw ([`Device::ready`]), and the pictures made
//!   on a device are let go of when the client makes its device again.

use std::collections::HashMap;

use dereth_client_sdk::primitives::{TextureData, TextureFormat};
use dereth_ui_kit::draw::TextureSink;
use dereth_ui_overlay::{
    OverlayItem, OverlayMaterial, OverlaySampler, OverlayTexture, OverlayVertex,
};

/// The Direct3D 9 numbers the drawing uses: the states it sets and the values it sets them to.
pub mod d3d {
    /// Render states.
    pub mod rs {
        pub const ZENABLE: u32 = 7;
        pub const FILLMODE: u32 = 8;
        pub const SHADEMODE: u32 = 9;
        pub const ZWRITEENABLE: u32 = 14;
        pub const ALPHATESTENABLE: u32 = 15;
        pub const SRCBLEND: u32 = 19;
        pub const DESTBLEND: u32 = 20;
        pub const CULLMODE: u32 = 22;
        pub const ZFUNC: u32 = 23;
        pub const ALPHABLENDENABLE: u32 = 27;
        pub const FOGENABLE: u32 = 28;
        pub const SPECULARENABLE: u32 = 29;
        pub const STENCILENABLE: u32 = 52;
        pub const LIGHTING: u32 = 137;
        pub const COLORWRITEENABLE: u32 = 168;
        pub const BLENDOP: u32 = 171;
        pub const SCISSORTESTENABLE: u32 = 174;
        pub const SRGBWRITEENABLE: u32 = 194;
        pub const SEPARATEALPHABLENDENABLE: u32 = 206;
    }
    /// Texture stage states.
    pub mod tss {
        pub const COLOROP: u32 = 1;
        pub const COLORARG1: u32 = 2;
        pub const COLORARG2: u32 = 3;
        pub const ALPHAOP: u32 = 4;
        pub const ALPHAARG1: u32 = 5;
        pub const ALPHAARG2: u32 = 6;
        pub const TEXCOORDINDEX: u32 = 11;
        pub const TEXTURETRANSFORMFLAGS: u32 = 24;
    }
    /// Sampler states.
    pub mod samp {
        pub const ADDRESSU: u32 = 1;
        pub const ADDRESSV: u32 = 2;
        pub const MAGFILTER: u32 = 5;
        pub const MINFILTER: u32 = 6;
        pub const MIPFILTER: u32 = 7;
        pub const SRGBTEXTURE: u32 = 11;
    }
    pub const FILL_SOLID: u32 = 3;
    pub const SHADE_GOURAUD: u32 = 2;
    pub const CULL_NONE: u32 = 1;
    pub const BLEND_ZERO: u32 = 1;
    pub const BLEND_SRCALPHA: u32 = 5;
    pub const BLEND_INVSRCALPHA: u32 = 6;
    pub const BLEND_INVDESTCOLOR: u32 = 10;
    pub const BLENDOP_ADD: u32 = 1;
    pub const TOP_DISABLE: u32 = 1;
    pub const TOP_SELECTARG1: u32 = 2;
    pub const TOP_SELECTARG2: u32 = 3;
    pub const TOP_MODULATE: u32 = 4;
    pub const TA_DIFFUSE: u32 = 0;
    pub const TA_TEXTURE: u32 = 2;
    pub const TEXF_NONE: u32 = 0;
    pub const TEXF_POINT: u32 = 1;
    pub const TEXF_LINEAR: u32 = 2;
    pub const TADDRESS_WRAP: u32 = 1;
    pub const TADDRESS_CLAMP: u32 = 3;
    /// A depth test passed where the new depth is no farther than what is there.
    pub const CMP_LESSEQUAL: u32 = 4;
    /// A vertex already on the screen, with a colour and one texture coordinate.
    pub const FVF_SCREEN: u32 = 0x004 | 0x040 | 0x100;
    /// Four bytes a pixel: alpha, red, green, blue (blue first in memory).
    pub const FMT_A8R8G8B8: u32 = 21;
    /// Memory the device keeps, and makes again itself after a reset.
    pub const POOL_MANAGED: u32 = 1;
    /// The transforms: world to view, and view to clip.
    pub const TS_VIEW: u32 = 2;
    pub const TS_PROJECTION: u32 = 3;
}

/// A texture made on the device, by the handle the device gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Texture(pub usize);

/// What a texture is made as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureDesc {
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub pool: u32,
}

/// The device's whole state as saved, by the handle the device gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saved(pub usize);

/// One vertex as the device takes it: its place on the screen in pixels (already transformed),
/// its colour (`0xAARRGGBB`) and its texture coordinate.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub color: u32,
    pub u: f32,
    pub v: f32,
}

/// The client's graphics device, as the drawing reaches it.
pub trait Device {
    /// Which device this is: the client may make its device again, and a picture made on one is
    /// never used on another.
    fn identity(&self) -> usize;
    /// Whether the device can draw now (it is not lost).
    fn ready(&mut self) -> bool;
    /// The size of what the device draws on now, in pixels.
    fn target_size(&mut self) -> Option<(u32, u32)>;
    /// Save every state the device holds.
    fn save(&mut self) -> Option<Saved>;
    /// Put back what [`Self::save`] saved, and let the saved copy go.
    fn restore(&mut self, saved: Saved);
    /// Open a scene to draw in; `false` when the device would not.
    fn begin_scene(&mut self) -> bool;
    fn end_scene(&mut self);
    fn render_state(&mut self, state: u32, value: u32);
    fn stage_state(&mut self, stage: u32, state: u32, value: u32);
    fn sampler_state(&mut self, sampler: u32, state: u32, value: u32);
    fn vertex_format(&mut self, format: u32);
    /// No programs of the client's own: the device's fixed drawing.
    fn no_shaders(&mut self);
    /// Draw on the whole of what is drawn on.
    fn viewport(&mut self, width: u32, height: u32);
    fn texture(&mut self, stage: u32, texture: Option<Texture>);
    /// Draw `vertices`, three to a triangle.
    fn triangles(&mut self, vertices: &[Vertex]);
    /// Make a texture holding `bgra` (four bytes a pixel, rows top to bottom), or none.
    fn create_texture(&mut self, desc: TextureDesc, bgra: &[u8]) -> Option<Texture>;
    fn release_texture(&mut self, texture: Texture);
    /// What is drawn on now, read back: its width, height and pixels (four bytes a pixel, blue
    /// first, rows top to bottom, every pixel opaque).
    ///
    /// # Errors
    /// The device would not give it back, saying why.
    fn read_target(&mut self) -> Result<(u32, u32, Vec<u8>), String>;
    /// The depth buffer the device draws with: its width, its height and its format, by
    /// Direct3D 9's number for it; none where it has none, or it cannot be read.
    fn depth_buffer(&mut self) -> Option<(u32, u32, u32)> {
        None
    }
    /// One of the device's transforms (Direct3D 9's number for it: [`d3d::TS_VIEW`],
    /// [`d3d::TS_PROJECTION`]) as it holds it now, row by row; none where it cannot be read.
    /// The rectangle (left, top, right, bottom, in the target's pixels) outside which nothing is
    /// drawn while the scissor test is on.
    fn scissor(&mut self, _rect: (i32, i32, i32, i32)) {}
    /// The scissor rectangle as the device holds it now; none where it cannot be read.
    fn scissor_now(&mut self) -> Option<(i32, i32, i32, i32)> {
        None
    }
    fn transform(&mut self, _kind: u32) -> Option<[f32; 16]> {
        None
    }
    /// A render state's value as the device holds it now; none where it cannot be read.
    fn render_state_now(&mut self, _state: u32) -> Option<u32> {
        None
    }
    /// A texture stage state's value as the device holds it now; none where it cannot be read.
    fn stage_state_now(&mut self, _stage: u32, _state: u32) -> Option<u32> {
        None
    }
}

/// What the drawing has done, for the test socket and the log.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PaintStats {
    /// Frames drawn.
    pub frames: u64,
    /// Triangles drawn, all told.
    pub triangles: u64,
    /// Frames the device could not draw (lost, or its state would not save).
    pub skipped: u64,
    /// Textures made and let go of, all told.
    pub made: u64,
    pub released: u64,
}

/// The pictures made on the device, and what has been drawn.
#[derive(Debug, Default)]
pub struct Painter {
    /// The device the pictures were made on.
    device: Option<usize>,
    textures: HashMap<OverlayTexture, (Texture, (u32, u32))>,
    pub stats: PaintStats,
}

/// The most triangles one draw call carries.
const TRIANGLES_PER_CALL: usize = 20_000;

impl Painter {
    /// Whether the pictures were made on `device`: false before the first and whenever the client
    /// made its device again.
    #[must_use]
    pub fn on(&self, device: &dyn Device) -> bool {
        self.device == Some(device.identity())
    }

    /// The pictures are to be made on `device` from now on.
    pub fn adopt(&mut self, device: &dyn Device) {
        self.device = Some(device.identity());
    }

    /// How many pictures are on the device now.
    #[must_use]
    pub fn textures(&self) -> usize {
        self.textures.len()
    }

    /// The kit's texture sink over `device`, drawing on `size` pixels.
    pub fn sink<'a>(&'a mut self, device: &'a mut dyn Device, size: (u32, u32)) -> Sink<'a> {
        Sink {
            painter: self,
            device,
            size,
        }
    }

    /// Draw `items` (the overlay's batches, in order) on `device`, drawing on `size` pixels, the
    /// device's state saved first and put back after. Whether anything was drawn.
    pub fn draw(
        &mut self,
        device: &mut dyn Device,
        items: &[OverlayItem],
        size: (u32, u32),
    ) -> bool {
        self.draw_at(device, items, size, None)
    }

    /// [`Self::draw`], every vertex at `depth` where one is given and tested against the depth
    /// the world was drawn with (passing at equal or nearer): text standing at a place in the
    /// world, hidden where the world stands in front of it.
    pub fn draw_at(
        &mut self,
        device: &mut dyn Device,
        items: &[OverlayItem],
        size: (u32, u32),
        depth: Option<f32>,
    ) -> bool {
        if items.is_empty() {
            return false;
        }
        let Some(saved) = device.save() else {
            self.stats.skipped += 1;
            return false;
        };
        // The client has closed its own scene by now; where it has not, the drawing goes in its.
        let opened = device.begin_scene();
        fixed_states(device, size);
        if depth.is_some() {
            device.render_state(d3d::rs::ZENABLE, 1);
            device.render_state(d3d::rs::ZFUNC, d3d::CMP_LESSEQUAL);
        }
        // The scissor rectangle is put back as the client had it: what a device's state is saved
        // with may leave it out.
        let scissor = device.scissor_now();
        let mut look: Option<(OverlayMaterial, OverlaySampler)> = None;
        let mut bound: Option<Texture> = None;
        let mut buf = Vec::new();
        for item in items {
            let OverlayItem::Triangles {
                material,
                texture,
                sampler,
                vertices,
                clip,
                ..
            } = item
            else {
                continue;
            };
            let Some(&(tex, _)) = self.textures.get(texture) else {
                continue;
            };
            if look.is_none_or(|(m, _)| m != *material) {
                blend(device, *material);
            }
            if look.is_none_or(|(_, s)| s != *sampler) {
                sampling(device, *sampler);
            }
            look = Some((*material, *sampler));
            if bound != Some(tex) {
                device.texture(0, Some(tex));
                bound = Some(tex);
            }
            // Cut to its clip: the scissor test on, its rectangle set; off for a batch with none.
            match clip {
                Some(c) => {
                    #[allow(clippy::cast_possible_wrap)] // a back buffer's pixels
                    device.scissor((
                        c.x as i32,
                        c.y as i32,
                        (c.x + c.width) as i32,
                        (c.y + c.height) as i32,
                    ));
                    device.render_state(d3d::rs::SCISSORTESTENABLE, 1);
                }
                None => device.render_state(d3d::rs::SCISSORTESTENABLE, 0),
            }
            buf.clear();
            buf.extend(vertices.iter().map(|v| {
                let mut out = on_screen(v, size);
                if let Some(z) = depth {
                    out.z = z;
                }
                out
            }));
            for chunk in buf.chunks(TRIANGLES_PER_CALL * 3) {
                let whole = chunk.len() - chunk.len() % 3;
                if whole > 0 {
                    device.triangles(&chunk[..whole]);
                    self.stats.triangles += (whole / 3) as u64;
                }
            }
        }
        if let Some(r) = scissor {
            device.scissor(r);
        }
        if opened {
            device.end_scene();
        }
        device.restore(saved);
        self.stats.frames += 1;
        true
    }
}

/// How far off the depth probe is drawn: past everything of the world but its farthest, which a
/// cleared depth buffer and the sky leave.
pub const PROBE_DEPTH: f32 = 0.9999;
/// The depth probe's colour: a half-clear magenta, plain in a picture of the frame.
pub const PROBE_COLOR: u32 = 0x80FF_00FF;

/// The states the depth probe sets, as `(stage, state)` for a texture stage's and `(None, state)`
/// for a render state: what [`states_now`] reads before and after it.
const PROBE_STATES: &[(Option<u32>, u32)] = &[
    (None, d3d::rs::ZENABLE),
    (None, d3d::rs::ZWRITEENABLE),
    (None, d3d::rs::ZFUNC),
    (None, d3d::rs::ALPHABLENDENABLE),
    (None, d3d::rs::SRCBLEND),
    (None, d3d::rs::DESTBLEND),
    (None, d3d::rs::CULLMODE),
    (None, d3d::rs::FOGENABLE),
    (None, d3d::rs::LIGHTING),
    (None, d3d::rs::ALPHATESTENABLE),
    (None, d3d::rs::COLORWRITEENABLE),
    (None, d3d::rs::SRGBWRITEENABLE),
    (Some(0), d3d::tss::COLOROP),
    (Some(0), d3d::tss::COLORARG1),
    (Some(0), d3d::tss::COLORARG2),
    (Some(0), d3d::tss::ALPHAOP),
    (Some(0), d3d::tss::ALPHAARG1),
    (Some(1), d3d::tss::COLOROP),
];

/// The probe's states as the device holds them: none of them where any cannot be read.
fn states_now(device: &mut dyn Device) -> Option<Vec<u32>> {
    PROBE_STATES
        .iter()
        .map(|&(stage, state)| match stage {
            None => device.render_state_now(state),
            Some(s) => device.stage_state_now(s, state),
        })
        .collect()
}

/// A state's name for the host's log: a render state's number, or a stage's and its state's.
fn state_name(stage: Option<u32>, state: u32) -> String {
    match stage {
        None => format!("render {state}"),
        Some(s) => format!("stage {s} {state}"),
    }
}

/// What the host's log says of the states the depth probe set: each put back, or which were not
/// and what they were before and after.
#[must_use]
pub fn probe_states_line(before: &[u32], after: &[u32]) -> String {
    let off: Vec<String> = PROBE_STATES
        .iter()
        .zip(before.iter().zip(after))
        .filter(|(_, (b, a))| b != a)
        .map(|(&(stage, state), (b, a))| format!("{} {b} then {a}", state_name(stage, state)))
        .collect();
    if off.is_empty() {
        format!(
            "scene-drawn: the depth probe put every state it sets back ({} read)",
            before.len()
        )
    } else {
        format!(
            "scene-drawn: the depth probe left states changed: {}",
            off.join(", ")
        )
    }
}

/// The control's colour: opaque cyan, drawn with no depth test, so it always shows.
pub const CONTROL_COLOR: u32 = 0xFF00_FFFF;
/// The control's side, in pixels.
const CONTROL_SIDE: f32 = 12.0;
/// The band's top and bottom, as shares of the screen's height: most of the view, so it crosses
/// the sky and the ground both wherever the horizon stands.
const BAND: (f32, f32) = (0.25, 0.75);
/// The depths the probe's ladder tries at each place it looks, nearest first: what passes the
/// depth test there bounds the depth the world was drawn at.
pub const LADDER: [f32; 7] = [0.5, 0.9, 0.99, 0.999, 0.9999, 0.99999, 1.0];

/// A ladder step's colour: opaque, its blue telling the step.
fn ladder_color(step: usize) -> u32 {
    0xFFFF_0000 | ((u32::try_from(step).unwrap_or(0) + 1) * 32)
}

/// The places in the band the probe looks at, in pixels: three rows (near its top, its middle
/// and near its bottom) of three (a sixth in from each side, and the middle).
#[must_use]
pub fn probe_points((w, h): (u32, u32)) -> Vec<(u32, u32)> {
    let mut out = Vec::with_capacity(9);
    for y in [(h * 3) / 10, h / 2, (h * 7) / 10] {
        for x in [w / 6, w / 2, (w * 5) / 6] {
            out.push((x, y));
        }
    }
    out
}

/// Where the control stands: its middle, in pixels, just over the band.
#[must_use]
pub fn control_point((w, h): (u32, u32)) -> (u32, u32) {
    (w / 2, h / 4 - 20)
}

/// The pixel at `(x, y)` of a frame read back (blue, green, red, alpha), as `0xAARRGGBB`.
fn pixel_at(frame: &(u32, u32, Vec<u8>), (x, y): (u32, u32)) -> Option<u32> {
    let (w, h, bytes) = frame;
    if x >= *w || y >= *h {
        return None;
    }
    let i = ((y * w + x) * 4) as usize;
    let p = bytes.get(i..i + 4)?;
    Some(u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
}

/// What the world's depth is at a place, by the farthest step of the ladder that passed there
/// (`None` when none did): from it to the next step, or at the farthest.
fn depth_words(rungs: &[f32], passed: Option<usize>) -> String {
    match passed {
        None => format!("nearer than {}", rungs[0]),
        Some(k) if k + 1 == rungs.len() => format!("at {}", rungs[k]),
        Some(k) => format!("{} to {}", rungs[k], rungs[k + 1]),
    }
}

/// A ladder of single pixels at `points`, one at each depth of `rungs` (nearest first), each
/// tested against the world's depth and left where it passes, then the frame read back: at each
/// point, the farthest rung that passed there (none where none did), the farthest depth there
/// that is not behind the world. None where the device could not be saved.
fn ladder(
    device: &mut dyn Device,
    size: (u32, u32),
    points: &[(u32, u32)],
    rungs: &[f32],
) -> Option<Vec<Option<usize>>> {
    use d3d::rs;
    let saved = device.save()?;
    let opened = device.begin_scene();
    plain_states(device, size);
    device.render_state(rs::ALPHABLENDENABLE, 0);
    device.render_state(rs::ZENABLE, 1);
    device.render_state(rs::ZFUNC, d3d::CMP_LESSEQUAL);
    for (k, &z) in rungs.iter().enumerate() {
        let mut v = Vec::with_capacity(points.len() * 6);
        for &(x, y) in points {
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = (x as f32, y as f32);
            v.extend(rect(x - 0.5, y - 0.5, x + 0.5, y + 0.5, z, ladder_color(k)));
        }
        device.triangles(&v);
    }
    if opened {
        device.end_scene();
    }
    device.restore(saved);
    let laddered = device.read_target().ok();
    Some(
        points
            .iter()
            .map(|&p| {
                let got = laddered.as_ref().and_then(|f| pixel_at(f, p));
                (0..rungs.len())
                    .rev()
                    .find(|&k| got == Some(ladder_color(k)))
            })
            .collect(),
    )
}

/// The colour (`0xRRGGBB`) of each of `points` in the frame `frame` read back, none outside it.
#[must_use]
pub fn colours_at(frame: &(u32, u32, Vec<u8>), points: &[(u32, u32)]) -> Vec<Option<u32>> {
    points
        .iter()
        .map(|&p| pixel_at(frame, p).map(|c| c & 0xFF_FFFF))
        .collect()
}

/// What a test saw at one place of something drawn through the world: whether it stands in front
/// of the world there (the world's depth there at or past its own), whether its pixel changed, and
/// the words for the log (`x,y in front|behind, its depth d, the world's depth there w, pixel
/// changed|unchanged`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepthLook {
    pub in_front: bool,
    pub changed: bool,
    pub words: String,
}

impl Painter {
    /// A test's look at places of what was drawn through the world, by the frame read back before
    /// it was drawn (`before`) and now, and a ladder of single pixels at the depths of [`LADDER`]
    /// and each place's own (`points`: a pixel and its depth): what the world's depth is at each
    /// place, so one under the ground or behind something is told from one in front of the world
    /// but too faint to change its pixel. None where the frame could not be read back.
    pub fn depth_looks(
        &mut self,
        device: &mut dyn Device,
        size: (u32, u32),
        before: Option<(u32, u32, Vec<u8>)>,
        points: &[(u32, u32, f32)],
    ) -> Option<Vec<DepthLook>> {
        let before = before?;
        let after = device.read_target().ok()?;
        let mut rungs: Vec<f32> = LADDER.to_vec();
        rungs.extend(points.iter().map(|p| p.2));
        rungs.sort_by(f32::total_cmp);
        rungs.dedup();
        let at: Vec<(u32, u32)> = points.iter().map(|p| (p.0, p.1)).collect();
        let passed = ladder(device, size, &at, &rungs)?;
        Some(
            points
                .iter()
                .zip(passed)
                .map(|(&(x, y, z), k)| {
                    let own = rungs.iter().position(|&r| r == z);
                    let in_front = matches!((k, own), (Some(k), Some(o)) if k >= o);
                    let changed = pixel_at(&before, (x, y)) != pixel_at(&after, (x, y));
                    DepthLook {
                        in_front,
                        changed,
                        words: format!(
                            "{x},{y} {}, its depth {z}, the world's depth there {}, pixel {}",
                            if in_front { "in front" } else { "behind" },
                            depth_words(&rungs, k),
                            if changed { "changed" } else { "unchanged" }
                        ),
                    }
                })
                .collect(),
        )
    }
}

/// A mark in the world a test looks at: what it says, where its dot falls on the screen (none
/// behind the camera), and its depth.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkLook {
    pub label: String,
    pub at: Option<(f32, f32)>,
    pub depth: f32,
}

impl Painter {
    /// A test's look at the plugins' marks in the world, by the frame read back before they were
    /// drawn (`before`) and now: for each mark, where its dot fell, whether its pixel there was
    /// drawn or the world hid it, its depth, and the world's depth there by a ladder of single
    /// pixels at the depths of [`LADDER`] and the mark's own. The host's log's lines.
    pub fn marks_seen(
        &mut self,
        device: &mut dyn Device,
        size: (u32, u32),
        before: Option<(u32, u32, Vec<u8>)>,
        marks: &[MarkLook],
    ) -> Vec<String> {
        let (Some(before), Ok(drawn)) = (before, device.read_target()) else {
            return vec!["scene-drawn: the marks could not be read back".to_owned()];
        };
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )] // a screen's pixels
        let pixel = |m: &MarkLook| {
            m.at.map(|(x, y)| (x.round(), y.round()))
                .filter(|&(x, y)| x >= 0.0 && y >= 0.0 && x < size.0 as f32 && y < size.1 as f32)
                .map(|(x, y)| (x as u32, y as u32))
        };
        let mut rungs: Vec<f32> = LADDER.to_vec();
        rungs.extend(marks.iter().map(|m| m.depth));
        rungs.sort_by(f32::total_cmp);
        rungs.dedup();
        let points: Vec<(u32, u32)> = marks.iter().filter_map(pixel).collect();
        let passed = ladder(device, size, &points, &rungs).unwrap_or_default();
        let mut depths = passed.into_iter();
        marks
            .iter()
            .map(|m| {
                let label = if m.label.is_empty() { "(no label)" } else { &m.label };
                match (m.at, pixel(m)) {
                    (None, _) => format!("scene-drawn: mark {label}: off screen, behind the camera"),
                    (Some((x, y)), None) => {
                        format!("scene-drawn: mark {label}: off screen, at {x:.0},{y:.0}")
                    }
                    (Some(_), Some(p)) => {
                        let shown = pixel_at(&before, p) != pixel_at(&drawn, p);
                        let world = depths
                            .next()
                            .map_or_else(|| "unread".to_owned(), |k| depth_words(&rungs, k));
                        format!(
                            "scene-drawn: mark {label}: {} at {},{}; its depth {}, the world's depth there {world}",
                            if shown { "drawn" } else { "hidden" },
                            p.0,
                            p.1,
                            m.depth
                        )
                    }
                }
            })
            .collect()
    }
}

/// A rectangle of two triangles, every corner `color` at depth `z`.
fn rect(x0: f32, y0: f32, x1: f32, y1: f32, z: f32, color: u32) -> [Vertex; 6] {
    let corner = |x, y| Vertex {
        x,
        y,
        z,
        rhw: 1.0,
        color,
        u: 0.0,
        v: 0.0,
    };
    let (a, b, c, d) = (
        corner(x0, y0),
        corner(x1, y0),
        corner(x1, y1),
        corner(x0, y1),
    );
    [a, b, c, a, c, d]
}

/// The states a probe's drawing shares: no picture, the vertex's own colour and alpha.
fn plain_states(device: &mut dyn Device, size: (u32, u32)) {
    use d3d::{rs, tss};
    fixed_states(device, size);
    device.render_state(rs::SRCBLEND, d3d::BLEND_SRCALPHA);
    device.render_state(rs::DESTBLEND, d3d::BLEND_INVSRCALPHA);
    device.texture(0, None);
    for (state, value) in [
        (tss::COLOROP, d3d::TOP_SELECTARG1),
        (tss::COLORARG1, d3d::TA_DIFFUSE),
        (tss::ALPHAOP, d3d::TOP_SELECTARG1),
        (tss::ALPHAARG1, d3d::TA_DIFFUSE),
    ] {
        device.stage_state(0, state, value);
    }
}

impl Painter {
    /// Whether the picture `key` is on the device.
    #[must_use]
    pub fn has(&self, key: OverlayTexture) -> bool {
        self.textures.contains_key(&key)
    }

    /// Triangles through the world (`vertices`, each its own colour, depth and perspective) on
    /// `device`, drawing on `size` pixels: with picture `texture` (repeating along it) times each
    /// corner's colour, or plain colour with none; tested against the depth the world was drawn
    /// with when `depth` (passing at equal or nearer), writing none; the device's state saved first
    /// and put back after. Whether anything was drawn: nothing where the picture is not on the
    /// device.
    pub fn world_triangles(
        &mut self,
        device: &mut dyn Device,
        size: (u32, u32),
        texture: Option<OverlayTexture>,
        vertices: &[Vertex],
        depth: bool,
    ) -> bool {
        use d3d::{rs, samp};
        if vertices.len() < 3 {
            return false;
        }
        let tex = match texture {
            Some(key) => match self.textures.get(&key) {
                Some(&(tex, _)) => Some(tex),
                None => return false,
            },
            None => None,
        };
        let Some(saved) = device.save() else {
            self.stats.skipped += 1;
            return false;
        };
        let opened = device.begin_scene();
        match tex {
            None => plain_states(device, size),
            Some(tex) => {
                fixed_states(device, size);
                blend(device, OverlayMaterial::Image);
                sampling(
                    device,
                    OverlaySampler {
                        point: false,
                        wrap_u: true,
                        wrap_v: false,
                    },
                );
                device.sampler_state(0, samp::ADDRESSU, d3d::TADDRESS_WRAP);
                device.texture(0, Some(tex));
            }
        }
        if depth {
            device.render_state(rs::ZENABLE, 1);
            device.render_state(rs::ZFUNC, d3d::CMP_LESSEQUAL);
        }
        for chunk in vertices.chunks(TRIANGLES_PER_CALL * 3) {
            let whole = chunk.len() - chunk.len() % 3;
            if whole > 0 {
                device.triangles(&chunk[..whole]);
                self.stats.triangles += (whole / 3) as u64;
            }
        }
        if opened {
            device.end_scene();
        }
        device.restore(saved);
        true
    }

    /// Plain triangles (`vertices`, each its own colour and depth) on `device`, drawing on `size`
    /// pixels, tested against the depth the world was drawn with when `depth` (passing at equal
    /// or nearer), the device's state saved first and put back after: the plugins' marks and
    /// shapes in the world. Whether anything was drawn.
    pub fn shapes(
        &mut self,
        device: &mut dyn Device,
        size: (u32, u32),
        vertices: &[Vertex],
        depth: bool,
    ) -> bool {
        use d3d::rs;
        if vertices.len() < 3 {
            return false;
        }
        let Some(saved) = device.save() else {
            self.stats.skipped += 1;
            return false;
        };
        let opened = device.begin_scene();
        plain_states(device, size);
        if depth {
            device.render_state(rs::ZENABLE, 1);
            device.render_state(rs::ZFUNC, d3d::CMP_LESSEQUAL);
        }
        for chunk in vertices.chunks(TRIANGLES_PER_CALL * 3) {
            let whole = chunk.len() - chunk.len() % 3;
            if whole > 0 {
                device.triangles(&chunk[..whole]);
                self.stats.triangles += (whole / 3) as u64;
            }
        }
        if opened {
            device.end_scene();
        }
        device.restore(saved);
        true
    }
}

impl Painter {
    /// A test's look at the world's depth under the interface: a band across the middle half of
    /// the screen, drawn as far off as the world goes ([`PROBE_DEPTH`]) and
    /// tested against the depth the world's drawing left, so it shows only where nothing of the
    /// world stands; and a small control square over it, drawn with no depth test, which always
    /// shows.
    ///
    /// With `check`, the probe also looks at what it did, through the device: the states it sets,
    /// read before it and after it is put back; the frame read back before and after it, at the
    /// control and at nine places in the band ([`probe_points`]), to tell where each was
    /// drawn; and, at those places, a ladder of single pixels at the depths of [`LADDER`], each
    /// tested against the world's depth, to tell what depth the world was drawn at there. The
    /// answer is the host's log's lines on them.
    pub fn depth_probe(
        &mut self,
        device: &mut dyn Device,
        size: (u32, u32),
        check: bool,
    ) -> Vec<String> {
        use d3d::rs;
        let mut said = Vec::new();
        let before = check.then(|| states_now(device)).flatten();
        let frame_before = check.then(|| device.read_target().ok()).flatten();
        let Some(saved) = device.save() else {
            self.stats.skipped += 1;
            return said;
        };
        let opened = device.begin_scene();
        plain_states(device, size);
        #[allow(clippy::cast_precision_loss)] // a screen's pixels
        let (w, h) = (size.0 as f32, size.1 as f32);
        device.render_state(rs::ZENABLE, 1);
        device.render_state(rs::ZFUNC, d3d::CMP_LESSEQUAL);
        device.triangles(&rect(
            0.0,
            h * BAND.0,
            w,
            h * BAND.1,
            PROBE_DEPTH,
            PROBE_COLOR,
        ));
        device.render_state(rs::ZENABLE, 0);
        let (cx, cy) = control_point(size);
        #[allow(clippy::cast_precision_loss)]
        let (cx, cy) = (cx as f32, cy as f32);
        let half = CONTROL_SIDE / 2.0;
        device.triangles(&rect(
            cx - half,
            cy - half,
            cx + half,
            cy + half,
            0.0,
            CONTROL_COLOR,
        ));
        self.stats.triangles += 4;
        if opened {
            device.end_scene();
        }
        device.restore(saved);
        let after = before.as_ref().and_then(|_| states_now(device));
        match (before, after) {
            (Some(b), Some(a)) => said.push(probe_states_line(&b, &a)),
            _ if check => {
                said.push("scene-drawn: the depth probe's states could not be read".to_owned());
            }
            _ => {}
        }
        if check {
            said.push(self.probe_seen(device, size, frame_before));
        }
        said
    }

    /// Where the probe drew, by the frame read back before it (`before`) and now, and the world's
    /// depth at each of its places by the ladder: the host's log's line.
    fn probe_seen(
        &mut self,
        device: &mut dyn Device,
        size: (u32, u32),
        before: Option<(u32, u32, Vec<u8>)>,
    ) -> String {
        let (Some(before), Ok(drawn)) = (before, device.read_target()) else {
            return "scene-drawn: the depth probe could not read the frame back".to_owned();
        };
        let changed = |at: (u32, u32)| pixel_at(&before, at) != pixel_at(&drawn, at);
        let control = pixel_at(&drawn, control_point(size)) == Some(CONTROL_COLOR);
        let points = probe_points(size);
        let band: Vec<bool> = points.iter().map(|&p| changed(p)).collect();
        let Some(passed) = ladder(device, size, &points, &LADDER) else {
            return "scene-drawn: the depth probe could not save the device for its ladder"
                .to_owned();
        };
        let depths: Vec<String> = points
            .iter()
            .zip(&passed)
            .map(|(p, &k)| format!("{},{} {}", p.0, p.1, depth_words(&LADDER, k)))
            .collect();
        let shown = band.iter().filter(|&&b| b).count();
        let at: Vec<String> = points
            .iter()
            .zip(&band)
            .map(|(p, &b)| format!("{},{} {}", p.0, p.1, if b { "drawn" } else { "hidden" }))
            .collect();
        format!(
            "scene-drawn: depth probe: the control {}; the band drawn at {shown} of {} places ({}); \
             the world's depth there ({}): {}",
            if control { "drawn" } else { "NOT drawn" },
            points.len(),
            at.join(", "),
            PROBE_DEPTH,
            depths.join(", ")
        )
    }
}

/// The states every batch shares: no depth, no culling, fog, lighting or programs of the
/// client's own; a vertex on the screen; the picture times the vertex colour.
fn fixed_states(device: &mut dyn Device, (w, h): (u32, u32)) {
    use d3d::{rs, samp, tss};
    device.no_shaders();
    device.vertex_format(d3d::FVF_SCREEN);
    device.viewport(w, h);
    for (state, value) in [
        (rs::ZENABLE, 0),
        (rs::ZWRITEENABLE, 0),
        (rs::ALPHATESTENABLE, 0),
        (rs::STENCILENABLE, 0),
        (rs::FILLMODE, d3d::FILL_SOLID),
        (rs::SHADEMODE, d3d::SHADE_GOURAUD),
        (rs::CULLMODE, d3d::CULL_NONE),
        (rs::FOGENABLE, 0),
        (rs::SPECULARENABLE, 0),
        (rs::LIGHTING, 0),
        (rs::SCISSORTESTENABLE, 0),
        (rs::SRGBWRITEENABLE, 0),
        (rs::COLORWRITEENABLE, 0xF),
        (rs::ALPHABLENDENABLE, 1),
        (rs::SEPARATEALPHABLENDENABLE, 0),
        (rs::BLENDOP, d3d::BLENDOP_ADD),
    ] {
        device.render_state(state, value);
    }
    for (state, value) in [
        (tss::COLORARG1, d3d::TA_TEXTURE),
        (tss::COLORARG2, d3d::TA_DIFFUSE),
        (tss::ALPHAARG1, d3d::TA_TEXTURE),
        (tss::ALPHAARG2, d3d::TA_DIFFUSE),
        (tss::TEXCOORDINDEX, 0),
        (tss::TEXTURETRANSFORMFLAGS, 0),
    ] {
        device.stage_state(0, state, value);
    }
    device.stage_state(1, tss::COLOROP, d3d::TOP_DISABLE);
    device.stage_state(1, tss::ALPHAOP, d3d::TOP_DISABLE);
    device.texture(1, None);
    for (state, value) in [
        (samp::ADDRESSU, d3d::TADDRESS_CLAMP),
        (samp::ADDRESSV, d3d::TADDRESS_CLAMP),
        (samp::MIPFILTER, d3d::TEXF_NONE),
        (samp::SRGBTEXTURE, 0),
    ] {
        device.sampler_state(0, state, value);
    }
}

/// How a batch meets what is drawn: blended by its alpha (a picture, or text in its vertices'
/// colour), or the frame's colour turned over.
fn blend(device: &mut dyn Device, material: OverlayMaterial) {
    use d3d::{rs, tss};
    let (src, dst, colour) = match material {
        OverlayMaterial::Image => (
            d3d::BLEND_SRCALPHA,
            d3d::BLEND_INVSRCALPHA,
            d3d::TOP_MODULATE,
        ),
        OverlayMaterial::Text => (
            d3d::BLEND_SRCALPHA,
            d3d::BLEND_INVSRCALPHA,
            d3d::TOP_SELECTARG2,
        ),
        OverlayMaterial::Invert => (d3d::BLEND_INVDESTCOLOR, d3d::BLEND_ZERO, d3d::TOP_MODULATE),
    };
    device.render_state(rs::SRCBLEND, src);
    device.render_state(rs::DESTBLEND, dst);
    device.stage_state(0, tss::COLOROP, colour);
    device.stage_state(0, tss::ALPHAOP, d3d::TOP_MODULATE);
}

/// A batch's sampling: one texel to a pixel, or blended between them.
fn sampling(device: &mut dyn Device, sampler: OverlaySampler) {
    use d3d::samp;
    let filter = if sampler.point {
        d3d::TEXF_POINT
    } else {
        d3d::TEXF_LINEAR
    };
    device.sampler_state(0, samp::MAGFILTER, filter);
    device.sampler_state(0, samp::MINFILTER, filter);
}

/// An overlay vertex (`-1..1` across the screen, up positive) on a screen of `size` pixels, its
/// texel centred on its pixel as Direct3D 9 places them.
#[must_use]
pub fn on_screen(v: &OverlayVertex, (w, h): (u32, u32)) -> Vertex {
    #[allow(clippy::cast_precision_loss)]
    let (w, h) = (w as f32, h as f32);
    Vertex {
        x: (v.position[0] + 1.0) / 2.0 * w - 0.5,
        y: (1.0 - v.position[1]) / 2.0 * h - 0.5,
        z: 0.0,
        rhw: 1.0,
        color: v.color,
        u: v.uv[0],
        v: v.uv[1],
    }
}

/// The kit's texture sink over the client's device.
pub struct Sink<'a> {
    painter: &'a mut Painter,
    device: &'a mut dyn Device,
    size: (u32, u32),
}

impl std::fmt::Debug for Sink<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sink").field("size", &self.size).finish()
    }
}

impl TextureSink for Sink<'_> {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn upload(&mut self, key: OverlayTexture, data: &TextureData) -> bool {
        if data.format != TextureFormat::Bgra8 || data.width == 0 || data.height == 0 {
            return false;
        }
        let Some(level) = data.levels.first() else {
            return false;
        };
        if level.len() < data.width as usize * data.height as usize * 4 {
            return false;
        }
        let desc = TextureDesc {
            width: data.width,
            height: data.height,
            format: d3d::FMT_A8R8G8B8,
            pool: d3d::POOL_MANAGED,
        };
        let Some(tex) = self.device.create_texture(desc, level) else {
            return false;
        };
        self.painter.stats.made += 1;
        if let Some((old, _)) = self
            .painter
            .textures
            .insert(key, (tex, (data.width, data.height)))
        {
            self.device.release_texture(old);
            self.painter.stats.released += 1;
        }
        true
    }

    fn release(&mut self, key: OverlayTexture) {
        if let Some((tex, _)) = self.painter.textures.remove(&key) {
            self.device.release_texture(tex);
            self.painter.stats.released += 1;
        }
    }
}
