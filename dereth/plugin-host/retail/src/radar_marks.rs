//! The plugins' blips on the retail client's radar (`overlay.radar`), placed as the radar places
//! its own: heading-up from the player, at the radar's range where the player stands, in the
//! radar's field of blips, and dimmed where the radar dims its own.
//!
//! - **The range** is the player's cell's: 75 metres outdoors, 25 inside (a building or a
//!   dungeon). The pixel radius stays; only the scale changes.
//! - **Placement.** A blip `right` metres to the player's right and `ahead` metres ahead goes at
//!   the field's middle plus `right × radius / range` across and less `ahead × radius / range`
//!   down, each cut toward zero to a whole pixel.
//! - **What is left out:** a blip at or past a metre inside the range, one whose pixel falls
//!   outside the field's square, and every blip while the radar is not shown.
//! - **Dimmed:** a blip 5 metres or more above or below the player at 65% of its colour.
//! - **Drawn** as a 3 by 3 square of its colour, at the radar's place on the screen.

use dereth_client_sdk::plugins::overlay::{Kind, Overlays};
use dereth_client_sdk::plugins::places;
use dereth_client_sdk::primitives::{CellId, Position};
use dereth_plugin_ui::Glyph;

/// The client's radar as it stands this frame: where its element starts on the screen, the
/// middle of its field of blips from that corner, the field's radius in pixels, and whether it is
/// on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarPanel {
    pub left: i32,
    pub top: i32,
    pub centre: (f32, f32),
    pub radius: i32,
    pub shown: bool,
}

/// How far the radar reaches from a player standing in `cell`, metres.
#[must_use]
pub fn radar_range(cell: CellId) -> f32 {
    if places::outdoors(cell) {
        75.0
    } else {
        25.0
    }
}

/// How far above or below the player a blip is dimmed from, metres.
pub const DIM_FROM: f64 = 5.0;
/// What a dimmed blip keeps of its colour.
pub const DIMMED: f32 = 0.65;
/// A blip's side, pixels.
pub const BLIP: i32 = 3;

/// Where on the screen a blip `right` and `ahead` metres from the player falls on `radar` at
/// `range` metres; none where the radar leaves it out.
#[must_use]
pub fn blip_at(radar: &RadarPanel, range: f32, right: f32, ahead: f32) -> Option<(i32, i32)> {
    let edge = range - 1.0;
    if right * right + ahead * ahead >= edge * edge || radar.radius <= 0 || range <= 0.0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)] // a radius of pixels
    let scale = radar.radius as f32 / range;
    // Cut toward zero, as the radar's own placement is.
    let x = dereth_client_sdk::num::to_i32((right * scale + radar.centre.0).trunc());
    let y = dereth_client_sdk::num::to_i32((radar.centre.1 - ahead * scale).trunc());
    let (cx, cy) = (
        dereth_client_sdk::num::to_i32(radar.centre.0.trunc()),
        dereth_client_sdk::num::to_i32(radar.centre.1.trunc()),
    );
    let r = radar.radius;
    if x < cx - r || x > cx + r || y < cy - r || y > cy + r {
        return None;
    }
    Some((radar.left + x, radar.top + y))
}

/// `color` (`0xRRGGBB`) at `k` of its brightness.
fn dimmed(color: u32, k: f32) -> u32 {
    let part = |shift: u32| {
        let c = f32::from(u8::try_from((color >> shift) & 0xFF).unwrap_or(0)) * k;
        u32::from(u8::try_from(dereth_client_sdk::num::to_i32(c.trunc())).unwrap_or(0)) << shift
    };
    part(16) | part(8) | part(0)
}

/// One plugin blip this frame: what it says, where it falls on the screen (none where the radar
/// leaves it out), its colour as drawn, and how far it is from the player on the ground, metres.
#[derive(Debug, Clone, PartialEq)]
pub struct Blip {
    pub label: String,
    pub at: Option<(i32, i32)>,
    pub color: u32,
    pub distance: f32,
}

/// Every plugin's blips on `radar` this frame, for the player at `me`; none while the radar is not
/// shown.
#[must_use]
pub fn radar_glyphs(overlays: &Overlays, me: &Position, radar: &RadarPanel) -> Vec<Glyph> {
    blips(overlays, me, radar)
        .into_iter()
        .filter_map(|b| {
            b.at.map(|(x, y)| Glyph::Dot {
                x,
                y,
                size: BLIP,
                color: b.color,
            })
        })
        .collect()
}

/// A test's account of the radar and every plugin blip on it this frame: the radar's place, field
/// and range, then each blip, where it falls or that it is left out.
#[must_use]
pub fn radar_lines(overlays: &Overlays, me: &Position, radar: &RadarPanel) -> Vec<String> {
    let mut out = vec![format!(
        "radar: {} at {},{}, its field's middle {},{} and radius {} pixels, its range {} m",
        if radar.shown { "shown" } else { "not shown" },
        radar.left,
        radar.top,
        radar.centre.0,
        radar.centre.1,
        radar.radius,
        radar_range(me.cell)
    )];
    for b in blips(overlays, me, radar) {
        let label = if b.label.is_empty() {
            "(no label)"
        } else {
            &b.label
        };
        out.push(match b.at {
            Some((x, y)) => format!(
                "radar: blip {label} at {x},{y}, {:.1} m off, colour {:06X}",
                b.distance, b.color
            ),
            None => format!("radar: blip {label} left out, {:.1} m off", b.distance),
        });
    }
    out
}

/// A test's look at the blips as drawn, by the frame read back after them (`after`): each blip the
/// radar places, drawn where its pixel has its colour, hidden where something else is there;
/// each it leaves out, off the radar.
#[must_use]
pub fn blips_seen(blips: &[Blip], after: &(u32, u32, Vec<u8>)) -> Vec<String> {
    blips
        .iter()
        .map(|b| {
            let label = if b.label.is_empty() {
                "(no label)"
            } else {
                &b.label
            };
            match b
                .at
                .and_then(|(x, y)| Some((u32::try_from(x).ok()?, u32::try_from(y).ok()?)))
            {
                Some(p) => {
                    let got = crate::draw::colours_at(after, &[p])[0];
                    format!(
                        "radar: look: blip {label} {} at {},{}",
                        if got == Some(b.color) {
                            "drawn"
                        } else {
                            "hidden"
                        },
                        p.0,
                        p.1
                    )
                }
                None => format!(
                    "radar: look: blip {label} off the radar, {:.1} m off",
                    b.distance
                ),
            }
        })
        .collect()
}

/// Every plugin's blip this frame: drawn where `at` says, or left out.
#[must_use]
pub fn blips(overlays: &Overlays, me: &Position, radar: &RadarPanel) -> Vec<Blip> {
    let range = radar_range(me.cell);
    let facing = places::heading(me).to_radians();
    let (mx, my, mz) = places::global(me);
    let (s, c) = (
        dereth_client_sdk::num::math::sin(facing),
        dereth_client_sdk::num::math::cos(facing),
    );
    let mut out = Vec::new();
    for m in &overlays.markers {
        let (Kind::Radar, Some(at)) = (m.kind, m.at.as_ref()) else {
            continue;
        };
        let (x, y, z) = places::global(at);
        let (dx, dy) = (x - mx, y - my);
        #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres within a radar's range.
        let (right, ahead) = ((dx * c - dy * s) as f32, (dx * s + dy * c) as f32);
        let k = if (z - mz).abs() < DIM_FROM {
            1.0
        } else {
            DIMMED
        };
        out.push(Blip {
            label: m.label.clone(),
            at: blip_at(radar, range, right, ahead).filter(|_| radar.shown),
            color: dimmed(m.color, k),
            distance: (right * right + ahead * ahead).sqrt(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{blip_at, dimmed, RadarPanel};

    const RADAR: RadarPanel = RadarPanel {
        left: 700,
        top: 10,
        centre: (60.0, 60.0),
        radius: 50,
        shown: true,
    };

    #[test]
    fn a_blip_goes_from_the_fields_middle_by_the_radius_over_the_range() {
        assert_eq!(blip_at(&RADAR, 75.0, 0.0, 0.0), Some((760, 70)));
        // 30 m ahead at 75 m: 20 pixels up; 15 m to the right: 10 pixels across.
        assert_eq!(blip_at(&RADAR, 75.0, 15.0, 30.0), Some((770, 50)));
        // Inside, the same 15 m is 30 pixels.
        assert_eq!(blip_at(&RADAR, 25.0, 15.0, 0.0), Some((790, 70)));
        // The sum cut toward zero: 1.4 pixels left of the middle at 60 is 58.6, so 58.
        assert_eq!(blip_at(&RADAR, 75.0, -2.1, 0.0), Some((758, 70)));
    }

    #[test]
    fn a_blip_at_or_past_a_metre_inside_the_range_is_left_out() {
        assert!(blip_at(&RADAR, 75.0, 0.0, 73.9).is_some());
        assert!(blip_at(&RADAR, 75.0, 0.0, 74.0).is_none());
        assert!(blip_at(&RADAR, 25.0, 23.0, 0.0).is_some());
        assert!(blip_at(&RADAR, 25.0, 24.0, 0.0).is_none());
    }

    #[test]
    fn a_look_says_a_blip_is_drawn_only_where_its_pixel_has_its_colour() {
        use super::{blips_seen, Blip};
        let blip = |at| Blip {
            label: "B".to_owned(),
            at,
            color: 0xFF_0000,
            distance: 12.0,
        };
        let mut frame = (4, 4, vec![0u8; 64]);
        let hidden = blips_seen(&[blip(Some((1, 2)))], &frame);
        assert_eq!(hidden, ["radar: look: blip B hidden at 1,2"]);
        // Blue, green, red, alpha: the blip's red.
        let i = (2 * 4 + 1) * 4;
        frame.2[i..i + 4].copy_from_slice(&[0, 0, 0xFF, 0xFF]);
        assert_eq!(
            blips_seen(&[blip(Some((1, 2))), blip(None)], &frame),
            [
                "radar: look: blip B drawn at 1,2",
                "radar: look: blip B off the radar, 12.0 m off"
            ]
        );
    }

    #[test]
    fn a_dimmed_colour_keeps_its_part_of_each_channel() {
        assert_eq!(dimmed(0xFF_80_00, 0.65), 0xA5_53_00);
        assert_eq!(dimmed(0x12_34_56, 1.0), 0x12_34_56);
    }
}
