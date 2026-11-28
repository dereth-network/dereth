//! How the grown frills (AC2's grass mats, ferns and small plants, [`crate::ac2_world::grown`]) are
//! drawn, as AC2 draws them.
//!
//! **Lit as the ground under them.** AC2 gives every vertex of a frill the frill's own up axis as
//! its normal, and leans the frill onto the slope it grows on, so a frill is lit as the ground
//! under it is, whatever way its blades face. A converted frill stands on AC1's ground leaning by
//! its band's fall ([`crate::ac2_world::grown::bands`]), so its vertices take the normal of the
//! slope it leans onto: up for one standing level.
//!
//! **As bright beside the ground as in AC2.** AC2 draws its ground's picture times the color its
//! ground kind gives each vertex (and the light, doubled), and a frill's picture times the light
//! alone (doubled too), so a frill stands brighter than its ground by one over that color. AC1
//! draws both by their pictures and the light, with no ground color, so each frill's pictures are
//! made brighter by one over the mean ground color under its placements in AC2
//! ([`crate::ac2_world::grown::ObjectStats::ground_color`]): beside the converted ground it
//! stands as AC2's stands beside AC2's.
//!
//! **Drawn only near.** AC2 draws its frills only in the land cells about the viewer's, fading
//! them out by 40 m at its highest frill distance. Each frill's models are given a detail record
//! of their own, as AC1's own models are: the model out to [`NEAR`] meters, then nothing (AC1's
//! terminating level, with no model). AC1 measures every detail distance past the player's
//! degrade distance (50 m unless the player moves it) and draws everything nearer than that at
//! its finest, so a frill shows out to that distance and [`NEAR`] beyond it.

use std::collections::BTreeMap;

use dereth_assets::{Decode as _, GfxObj, RenderSurface, Surface, SurfaceTexture};
use dereth_primitives::{DataId, EraId, Vec3};

use crate::ac2_world::art::{Ids, Records};

/// How far past the player's degrade distance a frill is drawn, meters: AC2's farthest frill
/// reach, its highest frill distance's two land cells of 20 m.
pub const NEAR: f32 = 40.0;

/// Every part in `parts` given a detail record of its own: drawn out to `near` meters past the
/// player's degrade distance, then nothing. A part with a record already keeps its levels, each
/// ending by `near` at the farthest, and ends in nothing after them. The parts are rewritten in
/// place, under their ids; how many were given a record.
pub fn near_only(
    parts: &[DataId],
    near: f32,
    ids: &mut Ids,
    out: &mut Records,
) -> Result<usize, String> {
    use dereth_assets::motion::{GfxObjDegradeInfo, GfxObjInfo};
    let mut made = 0;
    for &part in parts {
        let bytes = out
            .0
            .get(&part)
            .ok_or_else(|| format!("{part:?}: not made here"))?;
        let mut g = GfxObj::decode_payload(part, bytes).map_err(|e| format!("{part:?}: {e}"))?;
        let (id, mut levels) = match g.did_degrade {
            Some(d) => {
                let bytes = out
                    .0
                    .get(&d)
                    .ok_or_else(|| format!("{d:?}: not made here"))?;
                let info = GfxObjDegradeInfo::decode_payload(d, bytes)
                    .map_err(|e| format!("{d:?}: {e:?}"))?;
                (d, info.degrades)
            }
            None => {
                let level = GfxObjInfo {
                    gfxobj_id: part,
                    degrade_mode: 1,
                    min_dist: near,
                    ideal_dist: near,
                    max_dist: near,
                };
                (ids.next(0x11), vec![level])
            }
        };
        levels.retain(|l| l.gfxobj_id.0 != 0);
        for l in &mut levels {
            l.min_dist = l.min_dist.min(near);
            l.ideal_dist = l.ideal_dist.min(near);
            l.max_dist = l.max_dist.min(near);
        }
        if let Some(last) = levels.last_mut() {
            last.ideal_dist = near;
            last.max_dist = near;
        }
        levels.push(GfxObjInfo {
            gfxobj_id: DataId(0),
            degrade_mode: 1,
            min_dist: f32::MAX,
            ideal_dist: f32::MAX,
            max_dist: f32::MAX,
        });
        let info = GfxObjDegradeInfo {
            id,
            degrades: levels,
        };
        out.add(
            id,
            info.encode_for(EraId::Eor)
                .map_err(|e| format!("{id:?}: {e}"))?,
        );
        if g.did_degrade.is_none() {
            g.did_degrade = Some(id);
            g.flags |= 8;
            out.add(
                part,
                g.encode_for(EraId::Eor)
                    .map_err(|e| format!("{part:?}: {e}"))?,
            );
            made += 1;
        }
    }
    Ok(made)
}

/// AC1's pixel formats a frill's pictures come in.
const DXT1: u32 = 0x3154_5844;
const DXT3: u32 = 0x3354_5844;
const DXT5: u32 = 0x3554_5844;
const A8R8G8B8: u32 = dereth_ac2_convert::records::PFID_A8R8G8B8;

/// The least ground color a frill is brightened over, per channel: a ground AC2 colors darker
/// than this is taken at it.
const LEAST_GROUND: f32 = 0.05;

/// How much brighter each channel of a frill's pictures is made over a ground AC2 colors
/// `ground`: one over it.
#[must_use]
pub fn brightening(ground: [f32; 3]) -> [f32; 3] {
    ground.map(|c| 1.0 / c.max(LEAST_GROUND))
}

/// The normal of a frill's vertices where it leans `fall` meters a meter along its own y axis
/// (its height `z + fall * y`): the slope's own, up for one standing level.
#[must_use]
pub fn up_axis(fall: f32) -> Vec3 {
    let n = (1.0 + fall * fall).sqrt();
    Vec3::new(0.0, -fall / n, 1.0 / n)
}

/// A frill's surfaces and pictures made brighter, each once for each brightening.
#[derive(Default)]
pub struct Brightened {
    surfaces: BTreeMap<(DataId, [u32; 3]), DataId>,
    textures: BTreeMap<(DataId, [u32; 3]), DataId>,
    /// The pictures made brighter.
    pub pictures: usize,
}

impl Brightened {
    /// Every part in `parts` (each with how far it leans) of one frill made to draw as AC2 draws
    /// it: each vertex's normal the frill's up axis there ([`up_axis`]), each surface the one made
    /// brighter by `by` ([`brightening`]). The parts are rewritten in place, under their ids.
    pub fn finish(
        &mut self,
        parts: &[(DataId, f32)],
        by: [f32; 3],
        ids: &mut Ids,
        out: &mut Records,
    ) -> Result<(), String> {
        for &(part, fall) in parts {
            let bytes = out
                .0
                .get(&part)
                .ok_or_else(|| format!("{part:?}: not made here"))?;
            let mut g =
                GfxObj::decode_payload(part, bytes).map_err(|e| format!("{part:?}: {e}"))?;
            let up = up_axis(fall);
            for v in &mut g.vertex_array.vertices {
                v.normal = up;
            }
            let mut surfaces = Vec::with_capacity(g.surfaces.len());
            for &s in &g.surfaces {
                surfaces.push(self.surface(s, by, ids, out)?);
            }
            g.surfaces = surfaces;
            out.add(
                part,
                g.encode_for(EraId::Eor)
                    .map_err(|e| format!("{part:?}: {e}"))?,
            );
        }
        Ok(())
    }

    /// Surface `sid` made brighter by `by`: its picture's colors, or its own color.
    fn surface(
        &mut self,
        sid: DataId,
        by: [f32; 3],
        ids: &mut Ids,
        out: &mut Records,
    ) -> Result<DataId, String> {
        let key = (sid, by.map(f32::to_bits));
        if let Some(&made) = self.surfaces.get(&key) {
            return Ok(made);
        }
        let bytes = out
            .0
            .get(&sid)
            .ok_or_else(|| format!("{sid:?}: not made here"))?;
        let mut s = Surface::decode_payload(sid, bytes).map_err(|e| format!("{sid:?}: {e:?}"))?;
        if let Some(t) = s.orig_texture_id {
            s.orig_texture_id = Some(self.texture(t, by, ids, out)?);
        }
        if let Some(c) = s.color_value {
            s.color_value = Some(brighter_argb(c, by));
        }
        let made = ids.next(0x08);
        out.add(made, s.encode());
        self.surfaces.insert(key, made);
        Ok(made)
    }

    /// Image texture `tid` with every level's colors made brighter by `by`.
    fn texture(
        &mut self,
        tid: DataId,
        by: [f32; 3],
        ids: &mut Ids,
        out: &mut Records,
    ) -> Result<DataId, String> {
        let key = (tid, by.map(f32::to_bits));
        if let Some(&made) = self.textures.get(&key) {
            return Ok(made);
        }
        let bytes = out
            .0
            .get(&tid)
            .ok_or_else(|| format!("{tid:?}: not made here"))?;
        let mut st =
            SurfaceTexture::decode_payload(tid, bytes).map_err(|e| format!("{tid:?}: {e:?}"))?;
        let mut levels = Vec::with_capacity(st.source_levels.len());
        for &level in &st.source_levels {
            let bytes = out
                .0
                .get(&level)
                .ok_or_else(|| format!("{level:?}: not made here"))?;
            let rs = RenderSurface::decode_payload(level, bytes)
                .map_err(|e| format!("{level:?}: {e:?}"))?;
            let pixels = rs
                .payload(bytes)
                .ok_or_else(|| format!("{level:?}: its pixels are short"))?;
            let pixels = brighter_pixels(rs.format, pixels, by).ok_or_else(|| {
                format!("{level:?}: format {:#X} is not made brighter", rs.format)
            })?;
            let made = ids.next(0x06);
            out.add(made, RenderSurface { id: made, ..rs }.encode(&pixels));
            levels.push(made);
            self.pictures += 1;
        }
        let made = ids.next(0x05);
        st.id = made;
        st.source_levels = levels;
        out.add(made, st.encode());
        self.textures.insert(key, made);
        Ok(made)
    }
}

/// A channel made brighter, kept to a byte.
fn brighter(c: u32, by: f32) -> u32 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let v = (c as f32 * by).round().clamp(0.0, 255.0) as u32;
    v
}

/// An ARGB color with its red, green and blue made brighter by `by`.
fn brighter_argb(c: u32, by: [f32; 3]) -> u32 {
    let (a, r, g, b) = (c >> 24, (c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF);
    (a << 24) | (brighter(r, by[0]) << 16) | (brighter(g, by[1]) << 8) | brighter(b, by[2])
}

/// A 5:6:5 color made brighter by `by`.
fn brighter_565(c: u16, by: [f32; 3]) -> u16 {
    let c = u32::from(c);
    let (r5, g6, b5) = ((c >> 11) & 0x1F, (c >> 5) & 0x3F, c & 0x1F);
    let scale = |v: u32, most: u32, k: f32| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let s = (v as f32 * k).round().clamp(0.0, most as f32) as u32;
        s
    };
    let r = scale(r5, 31, by[0]);
    let g = scale(g6, 63, by[1]);
    let b = scale(b5, 31, by[2]);
    u16::try_from((r << 11) | (g << 5) | b).unwrap_or(u16::MAX)
}

/// A picture's pixels in AC1 format `format` with their colors made brighter by `by`, their
/// alpha as it was; `None` for a format not made brighter. A block-compressed picture keeps its
/// blocks, each block's two end colors made brighter: a DXT1 block keeps the order of its ends,
/// which says whether it holds clear texels, its texels' indices following any swap.
#[must_use]
pub fn brighter_pixels(format: u32, pixels: &[u8], by: [f32; 3]) -> Option<Vec<u8>> {
    let mut out = pixels.to_vec();
    match format {
        DXT1 => {
            for block in out.as_chunks_mut::<8>().0 {
                brighter_color_block(block, by, true);
            }
        }
        DXT3 | DXT5 => {
            for block in out.as_chunks_mut::<16>().0 {
                brighter_color_block(&mut block[8..], by, false);
            }
        }
        A8R8G8B8 => {
            for t in out.as_chunks_mut::<4>().0 {
                // Blue, green, red, alpha in memory.
                t[0] = u8::try_from(brighter(u32::from(t[0]), by[2])).unwrap_or(u8::MAX);
                t[1] = u8::try_from(brighter(u32::from(t[1]), by[1])).unwrap_or(u8::MAX);
                t[2] = u8::try_from(brighter(u32::from(t[2]), by[0])).unwrap_or(u8::MAX);
            }
        }
        _ => return None,
    }
    Some(out)
}

/// One color block (two 5:6:5 ends, then sixteen two-bit indices) made brighter. With `one_bit`
/// (DXT1) the block's mode is kept: four colors while the first end is the greater, else three
/// and clear.
fn brighter_color_block(block: &mut [u8], by: [f32; 3], one_bit: bool) {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let mut idx = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    let (mut n0, mut n1) = (brighter_565(c0, by), brighter_565(c1, by));
    if one_bit {
        let four = c0 > c1;
        if four && n0 <= n1 {
            if n0 < n1 {
                // Ends swapped: 0 and 1 trade places, as do the thirds 2 and 3.
                std::mem::swap(&mut n0, &mut n1);
                idx ^= 0x5555_5555;
            } else {
                // Ends made the same color: every texel is it.
                idx = 0;
                if n1 > 0 {
                    n1 -= 1;
                } else {
                    n0 = 1;
                }
            }
        } else if !four && n0 > n1 {
            // Three colors and clear: 0 and 1 trade places, the middle and clear stay.
            std::mem::swap(&mut n0, &mut n1);
            let mut swapped = 0u32;
            for t in 0..16 {
                let i = (idx >> (2 * t)) & 3;
                let j = match i {
                    0 => 1,
                    1 => 0,
                    other => other,
                };
                swapped |= j << (2 * t);
            }
            idx = swapped;
        }
    }
    block[0..2].copy_from_slice(&n0.to_le_bytes());
    block[2..4].copy_from_slice(&n1.to_le_bytes());
    block[4..8].copy_from_slice(&idx.to_le_bytes());
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the AC2 world's grown frills, drawn as AC2 draws them)
    use super::*;

    fn decoded(format: u32, pixels: &[u8], w: u32, h: u32) -> Vec<u8> {
        use dereth_render_cpu::pixel_format::PixelFormatId;
        dereth_render_cpu::dxt::decode(PixelFormatId::from_raw(format), pixels, w, h)
            .expect("it decodes")
    }

    /// A DXT1 block of the two ends and the sixteen indices.
    fn block(c0: u16, c1: u16, idx: u32) -> Vec<u8> {
        let mut b = c0.to_le_bytes().to_vec();
        b.extend_from_slice(&c1.to_le_bytes());
        b.extend_from_slice(&idx.to_le_bytes());
        b
    }

    #[test]
    fn a_frill_over_ground_ac2_colors_darker_is_made_that_much_brighter() {
        let by = brightening([0.8, 0.5, 1.0]);
        assert!((by[0] - 1.25).abs() < 1e-6 && (by[1] - 2.0).abs() < 1e-6);
        assert!((by[2] - 1.0).abs() < 1e-6);
        // Ground AC2 colors black is taken at the least color.
        assert!((brightening([0.0; 3])[0] - 1.0 / LEAST_GROUND).abs() < 1e-3);
    }

    #[test]
    fn a_leaning_frill_is_lit_by_the_slope_it_leans_onto() {
        let up = up_axis(0.0);
        assert!((up.z - 1.0).abs() < 1e-6 && up.y.abs() < 1e-6);
        // Leaning 0.5 m a meter up its own y axis: its surface z = 0.5 y, whose normal tips
        // back along -y.
        let n = up_axis(0.5);
        assert!((n.x * n.x + n.y * n.y + n.z * n.z - 1.0).abs() < 1e-6);
        assert!(
            (n.y * 1.0 + n.z * 0.5).abs() < 1e-6,
            "{n:?} is not across the slope"
        );
        assert!(n.y < 0.0 && n.z > 0.0);
    }

    #[test]
    fn every_texel_of_a_picture_is_made_brighter_and_its_clear_texels_stay_clear() {
        // A four-color block of a dark green and a darker one, and a three-color block with clear
        // texels: each texel's colour scaled, the clear ones clear.
        let green = (6u16 << 11) | (20 << 5) | 2;
        let darker = (3u16 << 11) | (10 << 5) | 1;
        let mut px = block(
            green,
            darker,
            0b11_10_01_00_11_10_01_00_11_10_01_00_11_10_01_00,
        );
        px.extend(block(
            darker,
            green,
            0b11_11_00_01_11_11_00_01_11_11_00_01_11_11_00_01,
        ));
        let before = decoded(DXT1, &px, 8, 4);
        let by = [1.25, 1.25, 1.25];
        let after = decoded(DXT1, &brighter_pixels(DXT1, &px, by).expect("DXT1"), 8, 4);
        for (b, a) in before.chunks(4).zip(after.chunks(4)) {
            assert_eq!(b[3], a[3], "alpha {b:?} -> {a:?}");
            if b[3] == 0 {
                continue;
            }
            for k in 0..3 {
                let want = f32::from(b[k]) * 1.25;
                assert!(
                    (f32::from(a[k]) - want).abs() <= 9.0,
                    "{b:?} -> {a:?}: channel {k} wants about {want}"
                );
            }
        }
        assert!(after.chunks(4).filter(|t| t[3] == 0).count() == 8);
    }

    #[test]
    fn a_block_whose_ends_meet_once_brightened_keeps_its_four_colors() {
        // Both ends clamp to white: the block still holds no clear texel.
        let near_white = 0xFFDF;
        let px = block(0xFFFF, near_white, 0xFFFF_FFFF);
        let after = decoded(
            DXT1,
            &brighter_pixels(DXT1, &px, [4.0; 3]).expect("DXT1"),
            4,
            4,
        );
        assert!(
            after.chunks(4).all(|t| t[3] == 255 && t[0] >= 248),
            "{after:?}"
        );
    }

    #[test]
    fn a_32_bit_picture_is_made_brighter_channel_by_channel_and_keeps_its_alpha() {
        // Blue, green, red, alpha.
        let px = [10u8, 100, 200, 77];
        let out = brighter_pixels(A8R8G8B8, &px, [1.5, 2.0, 3.0]).expect("32 bit");
        assert_eq!(out, vec![30, 200, 255, 77]);
        assert!(brighter_pixels(0x1234, &px, [1.0; 3]).is_none());
    }

    /// A frill part made in `out`, with a detail record of `levels` (each level's model, 0 for
    /// the part itself, and how far it is drawn) when given.
    fn frill_part(out: &mut Records, ids: &mut Ids, levels: Option<Vec<(u32, f32)>>) -> DataId {
        use dereth_assets::motion::{GfxObjDegradeInfo, GfxObjInfo};
        let id = ids.next(0x01);
        let did = levels.map(|l| {
            let d = ids.next(0x11);
            let degrades = l
                .into_iter()
                .map(|(g, far)| GfxObjInfo {
                    gfxobj_id: if g == 0 { id } else { DataId(g) },
                    degrade_mode: 1,
                    min_dist: far,
                    ideal_dist: far,
                    max_dist: far,
                })
                .collect();
            let info = GfxObjDegradeInfo { id: d, degrades };
            out.add(d, info.encode_for(EraId::Eor).expect("encodes"));
            d
        });
        let g = GfxObj {
            id,
            flags: if did.is_some() { 8 } else { 0 },
            surfaces: Vec::new(),
            vertex_array: dereth_assets::VertexArray {
                vertex_type: 1,
                vertices: Vec::new(),
            },
            physics_polygons: Vec::new(),
            physics_bsp: None,
            sort_center: Vec3::ZERO,
            polygons: Vec::new(),
            drawing_bsp: None,
            did_degrade: did,
        };
        out.add(id, g.encode_for(EraId::Eor).expect("encodes"));
        id
    }

    /// The detail record part `id` names.
    fn record_of(out: &Records, id: DataId) -> dereth_assets::motion::GfxObjDegradeInfo {
        let g = GfxObj::decode_payload(id, &out.0[&id]).expect("decodes");
        assert_eq!(g.flags & 8, 8, "it names a detail record");
        let d = g.did_degrade.expect("a detail record");
        dereth_assets::motion::GfxObjDegradeInfo::decode_payload(d, &out.0[&d]).expect("decodes")
    }

    /// Each level's model and how far past the degrade distance it is drawn.
    fn levels_of(out: &Records, id: DataId) -> Vec<(u32, f32)> {
        record_of(out, id)
            .degrades
            .iter()
            .map(|l| (l.gfxobj_id.0, l.max_dist))
            .collect()
    }

    #[test]
    fn a_frills_levels_end_by_its_reach_and_then_in_nothing() {
        let (mut out, mut ids) = (Records::default(), Ids::default());
        let plain = frill_part(&mut out, &mut ids, None);
        let two = 0x0100_0042;
        let levelled = frill_part(&mut out, &mut ids, Some(vec![(0, 12.0), (two, f32::MAX)]));
        assert_eq!(
            near_only(&[plain, levelled], NEAR, &mut ids, &mut out),
            Ok(1)
        );
        assert_eq!(levels_of(&out, plain), vec![(plain.0, NEAR), (0, f32::MAX)]);
        assert_eq!(
            levels_of(&out, levelled),
            vec![(levelled.0, 12.0), (two, NEAR), (0, f32::MAX)]
        );
        // Made again, it stays as it is.
        assert_eq!(near_only(&[plain], NEAR, &mut ids, &mut out), Ok(0));
        assert_eq!(levels_of(&out, plain), vec![(plain.0, NEAR), (0, f32::MAX)]);
    }

    #[test]
    fn a_frill_is_drawn_within_the_degrade_distance_and_its_reach_past_it_and_not_beyond() {
        let (mut out, mut ids) = (Records::default(), Ids::default());
        let part = frill_part(&mut out, &mut ids, None);
        near_only(&[part], NEAR, &mut ids, &mut out).expect("made");
        let info = record_of(&out, part);
        // AC1's own choice: the distance less the degrade distance, floored at 0, against each
        // level's ideal distance, the last level past them all.
        let drawn = |distance: f32, degrade_distance: f32| {
            let d = (distance - degrade_distance).max(0.0);
            let k = info
                .degrades
                .iter()
                .position(|l| d < l.ideal_dist)
                .unwrap_or(info.degrades.len() - 1);
            info.degrades[k].gfxobj_id.0 != 0
        };
        assert!(drawn(5.0, 50.0) && drawn(89.0, 50.0) && !drawn(91.0, 50.0));
        assert!(drawn(0.0, 0.0) && drawn(39.0, 0.0) && !drawn(41.0, 0.0));
    }

    #[test]
    fn a_surface_color_is_made_brighter_and_keeps_its_alpha() {
        assert_eq!(brighter_argb(0x8040_2010, [2.0, 2.0, 2.0]), 0x8080_4020);
    }
}
