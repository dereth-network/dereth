//! AC2's dungeon lights as AC1's: a point light on a setup of no parts, which a room's static
//! stands for; and the lights a set of AC2's dungeons use, by color and reach.

use std::collections::BTreeMap;

use auberean_world::inside::{Light, LightKind};
use dereth_primitives::{DataId, EraId, Frame, Quat, Vec3};

use crate::records::{NewIds, Records};
use crate::source::Ac2;

/// An AC1 light's intensity, as the rooms Lyceum builds are lit.
pub const LIGHT_INTENSITY: f32 = 100.0;

/// How bright an AC2 dungeon light is made, as AC1's intensity for each unit of AC2's own
/// strength and square meter of its reach.
///
/// AC1 lights a surface by its light's intensity over the square of its distance, near enough,
/// and gives no light past its reach; AC2 lights it by its light's strength over
/// `1 + 10 (d / reach)^2`. AC1's intensity `strength * AC2_LIGHT_STRENGTH * reach^2` comes
/// closest to AC2's light across the reach without a wall near the light washing out to its
/// color.
pub const AC2_LIGHT_STRENGTH: f32 = dereth_assets::ac2_content::dungeon_light::LIGHT_STRENGTH;

/// AC1's intensity for an AC2 dungeon light of `strength` reaching `reach` meters
/// ([`AC2_LIGHT_STRENGTH`]), never past [`LIGHT_INTENSITY`].
#[must_use]
pub fn ac2_intensity(strength: f32, reach: f32) -> f32 {
    (strength.max(0.0) * AC2_LIGHT_STRENGTH * reach * reach).min(LIGHT_INTENSITY)
}

/// A light and nothing else: a setup of no parts with one point light of `color` (ARGB) reaching
/// `reach` at its origin.
/// # Errors
/// A setup that will not encode.
pub fn light_setup(
    color: u32,
    reach: f32,
    ids: &mut dyn NewIds,
    out: &mut Records,
) -> Result<DataId, String> {
    light_setup_of(
        color,
        reach,
        LIGHT_INTENSITY,
        &light_name(color, reach),
        ids,
        out,
    )
}

/// An AC2 dungeon light `l` as AC1's: a setup of no parts with one point light of its color,
/// reaching its reach, as bright as [`ac2_intensity`] makes it.
/// # Errors
/// A setup that will not encode.
pub fn ac2_light_setup(
    l: &Light,
    ids: &mut dyn NewIds,
    out: &mut Records,
) -> Result<DataId, String> {
    let (color, reach) = (argb(l), l.most_range.max(l.range));
    let intensity = ac2_intensity(l.intensity, reach);
    let name = format!("{} at {intensity:.2}", light_name(color, reach));
    light_setup_of(color, reach, intensity, &name, ids, out)
}

fn light_setup_of(
    color: u32,
    reach: f32,
    intensity: f32,
    name: &str,
    ids: &mut dyn NewIds,
    out: &mut Records,
) -> Result<DataId, String> {
    use dereth_assets::geometry::{LightInfo, Placement, SetupOrder};
    use dereth_assets::{Setup, Sphere};
    let id = ids.next_for(0x02, name);
    let sphere = Sphere {
        center: Vec3::ZERO,
        radius: 0.1,
    };
    let setup = Setup {
        id,
        flags: 0,
        parts: Vec::new(),
        parent_index: None,
        default_scale: None,
        allow_free_heading: false,
        has_physics_bsp: false,
        holding_locations: BTreeMap::new(),
        connection_points: BTreeMap::new(),
        placement_frames: BTreeMap::from([(
            0,
            Placement {
                frames: Vec::new(),
                hooks: Vec::new(),
            },
        )]),
        cylspheres: Vec::new(),
        spheres: Vec::new(),
        height: 0.0,
        radius: 0.0,
        step_up_height: 0.0,
        step_down_height: 0.0,
        sorting_sphere: sphere,
        selection_sphere: sphere,
        lights: BTreeMap::from([(
            0,
            LightInfo {
                frame: Frame::new(Vec3::ZERO, Quat::IDENTITY),
                color_argb: color,
                intensity,
                falloff: reach,
                cone_angle: 0.0,
            },
        )]),
        default_anim_id: DataId(0),
        default_script_id: DataId(0),
        default_mtable_id: DataId(0),
        default_stable_id: DataId(0),
        default_phstable_id: DataId(0),
        written_order: SetupOrder::default(),
    };
    out.add(
        id,
        setup
            .encode_for(EraId::Eor)
            .map_err(|e| format!("{id:?}: {e}"))?,
    );
    Ok(id)
}

/// What a light is called by its color and reach: `light ffd450 12m`, its reach to a tenth when it
/// is not a whole meter (`light ffd450 12.5m`).
#[must_use]
pub fn light_name(color: u32, reach: f32) -> String {
    let rgb = color & 0x00FF_FFFF;
    if (reach - reach.round()).abs() < 0.05 {
        format!("light {rgb:06x} {reach:.0}m")
    } else {
        format!("light {rgb:06x} {reach:.1}m")
    }
}

/// A light's color as AC1 packs it, opaque.
#[must_use]
pub fn argb(l: &Light) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    0xFF00_0000 | (c(l.color.r) << 16) | (c(l.color.g) << 8) | c(l.color.b)
}

/// The point lights AC2's dungeons in `blocks` light their rooms with, by color (AC1's packing)
/// and reach (meters, to a tenth), each with how many of them stand in those dungeons, most first.
#[must_use]
pub fn dungeon_lights(ac2: &Ac2, blocks: &[(i32, i32)]) -> Vec<(u32, f32, usize)> {
    let mut seen: BTreeMap<(u32, i32), usize> = BTreeMap::new();
    for &(x, y) in blocks {
        let Some(li) = ac2.records().light_info(x, y) else {
            continue;
        };
        for l in &li.lights {
            let o = auberean_primitives::Vec3::new(l.origin.x, l.origin.y, l.origin.z);
            let (light, _, _) = Light::of_properties(l.cell.0, o, &l.properties);
            if light.kind == LightKind::Directional {
                continue;
            }
            let reach = light.most_range.max(light.range);
            let tenths = dereth_primitives::num::to_i32((reach * 10.0).round());
            *seen.entry((argb(&light), tenths)).or_default() += 1;
        }
    }
    let mut out: Vec<(u32, f32, usize)> = seen
        .into_iter()
        .map(|((c, r), n)| {
            #[allow(clippy::cast_precision_loss)] // tenths of meters
            let reach = r as f32 / 10.0;
            (c, reach, n)
        })
        .collect();
    out.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)).then(a.1.total_cmp(&b.1)));
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: AC2's dungeon lights as AC1's)
    use super::*;

    /// Behaviour: none (tooling: an AC2 dungeon light's strength as AC1's intensity)
    #[test]
    fn an_ac2_lights_intensity_grows_with_its_strength_and_the_square_of_its_reach() {
        assert!((ac2_intensity(0.5, 10.0) - 7.0).abs() < 1e-4);
        assert!((ac2_intensity(1.0, 10.0) - 14.0).abs() < 1e-4);
        assert!((ac2_intensity(0.5, 20.0) - 28.0).abs() < 1e-4);
        // Never past AC1's brightest, and a light of no strength gives none.
        assert_eq!(ac2_intensity(1.0, 100.0), LIGHT_INTENSITY);
        assert_eq!(ac2_intensity(-1.0, 10.0), 0.0);
    }

    #[test]
    fn a_light_is_named_by_its_color_and_its_reach_to_a_tenth_when_not_whole() {
        assert_eq!(light_name(0xFFFF_D450, 12.0), "light ffd450 12m");
        assert_eq!(light_name(0xFFFF_D450, 12.5), "light ffd450 12.5m");
        assert_eq!(light_name(0xFF02_9502, 8.02), "light 029502 8m");
    }
}
