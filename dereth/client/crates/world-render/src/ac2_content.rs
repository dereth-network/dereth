//! What draws a world converted from Asheron's Call 2 as it was made to be seen: here, the light of
//! its dungeons, which a world's dungeon light record names
//! ([`dereth_assets::ac2_content::dungeon_light`]).
//!
//! Nothing here reaches the game's own content. A dungeon is lit this way only when the world's
//! own record names its cells; every other dungeon, and every dungeon of a world without the
//! record, as every retail world is, is lit as the game lights it ([`crate::lighting`]). These
//! are not differences from the game to correct: they are what a converted world needs on top
//! of it.

use dereth_primitives::{CellId, Frame, Vec3};

use crate::lighting::{config_hardware_light, D3dLight, LightInfo, LightPools, LightType};

/// How much of a world's own dungeon's ambient lights it: the ambient its dungeon light names, as
/// it names it, in place of [`INDOOR_AMBIENT_LEVEL`](crate::lighting::INDOOR_AMBIENT_LEVEL)'s
/// white; the room's doubled light ([`ROOM_LIGHT_SCALE`]) doubles it as Asheron's Call 2 does.
pub const DUNGEON_AMBIENT_SCALE: f32 = 1.0;
/// How much a world's own room doubles its lit colour by before its picture takes it, as Asheron's
/// Call 2's stages double theirs (`MODULATE2X`): the room's own light, the ambient and the lights
/// about it, all together.
pub const ROOM_LIGHT_SCALE: f32 = 2.0;

/// How much a converted dungeon's lit color of what stands in it is multiplied by: Asheron's Call 2's
/// object programs double their light (`2 × (light + ambient) × diffuse`), as its room stages do.
pub const OBJECT_LIGHT_SCALE: f32 = 2.0;

/// The viewer light's intensity in a world's own dungeon, in place of
/// [`VIEWER_LIGHT_INTENSITY`](crate::lighting::VIEWER_LIGHT_INTENSITY), while
/// [`DUNGEON_VIEWER_LIGHT`] keeps it.
pub const DUNGEON_VIEWER_LIGHT_INTENSITY: f32 = 1.0;
/// Whether a world's own dungeon keeps the light the viewer carries. Asheron's Call 2 has none;
/// the game has one everywhere.
pub const DUNGEON_VIEWER_LIGHT: bool = false;
/// How sharply a world's own dungeon's light falls off on what stands in it: its strength over
/// `1 + DUNGEON_LIGHT_FALLOFF (d / reach)^2`.
pub const DUNGEON_LIGHT_FALLOFF: f32 = 10.0;

/// The light type a world's own dungeon's light reaches the shader as: a point light that falls
/// off as `1 / (1 + DUNGEON_LIGHT_FALLOFF (d / reach)^2)`, its reach two thirds of its range, in
/// place of the game's `1 / d`. Not one of the game's types.
pub const D3DLIGHT_DUNGEON_POINT: u32 = 4;

/// A world's own dungeon's light as the hardware lights what stands in the dungeon:
/// [`config_hardware_light`]'s record, but a point light's diffuse is its color times its own
/// strength, read back from its intensity ([`dereth_assets::ac2_content::dungeon_light::LIGHT_STRENGTH`]),
/// and it falls off as `1 / (1 + DUNGEON_LIGHT_FALLOFF (d / reach)^2)` in place of `1 / d`.
#[must_use]
pub fn dungeon_hardware_light(info: &LightInfo) -> D3dLight {
    let mut l = config_hardware_light(info);
    let reach2 = info.falloff * info.falloff;
    if info.light_type == LightType::Point && reach2 > 0.0 {
        let strength =
            info.intensity / (dereth_assets::ac2_content::dungeon_light::LIGHT_STRENGTH * reach2);
        l.diffuse = info.color.map(|c| c * strength);
        l.attenuation = [1.0, 0.0, DUNGEON_LIGHT_FALLOFF / reach2];
        l.light_type = D3DLIGHT_DUNGEON_POINT;
        l.converted = true;
    }
    l
}

impl LightPools {
    /// Add one static `LIGHTOBJ` of a world's own dungeon: as
    /// [`Self::add_static_from`], but what stands in the dungeon is lit by
    /// [`dungeon_hardware_light`]. The rooms' own light, burned in from the same light, is the
    /// game's.
    /// Add one dynamic light a converted land's setup carries
    /// ([`dereth_assets::ac2_content::is_converted_setup`]) in a dungeon its world names: lit as
    /// the dungeon's own lights are ([`dungeon_hardware_light`]), the converted world's own.
    pub fn add_dungeon_dynamic_from(
        &mut self,
        info: &LightInfo,
        cell_id: CellId,
        frame: &Frame,
        player_origin: Vec3,
    ) {
        self.add_from(
            false,
            info,
            cell_id,
            frame,
            player_origin,
            dungeon_hardware_light,
        );
    }

    pub fn add_dungeon_static_from(
        &mut self,
        info: &LightInfo,
        cell_id: CellId,
        frame: &Frame,
        player_origin: Vec3,
    ) {
        self.add_from(
            true,
            info,
            cell_id,
            frame,
            player_origin,
            dungeon_hardware_light,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light_at(x: f32, falloff: f32) -> LightInfo {
        LightInfo {
            offset: Frame::new(Vec3::new(x, 0.0, 0.0), dereth_primitives::Quat::IDENTITY),
            color: [1.0, 0.5, 0.25],
            intensity: 1.0,
            falloff,
            ..LightInfo::default()
        }
    }

    /// Behaviour: rendering.lighting.a-worlds-own-dungeon-lights-what-stands-in-it-by-its-own-falloff
    /// A world's own dungeon's light of strength 0.8 reaching 6 m, written at the intensity its
    /// strength makes: what stands in the dungeon takes the strength, falling off over
    /// `1 + 10 (d / reach)^2` (a tenth and a bit at the reach), where the game's hardware light
    /// is the full intensity over `d`. The pool's dungeon add keeps the light itself, which the
    /// rooms burn in, as the game's.
    #[test]
    fn a_dungeons_own_light_falls_off_on_what_stands_in_it_as_the_dungeon_lights_it() {
        let reach = 6.0;
        let strength = 0.8;
        let l = LightInfo {
            intensity: strength
                * dereth_assets::ac2_content::dungeon_light::LIGHT_STRENGTH
                * reach
                * reach,
            ..light_at(0.0, reach)
        };
        let game = config_hardware_light(&l);
        let own = dungeon_hardware_light(&l);
        for k in 0..3 {
            assert!(
                (own.diffuse[k] - l.color[k] * strength).abs() < 1e-5,
                "{own:?}"
            );
            assert!((game.diffuse[k] - l.color[k] * l.intensity).abs() < 1e-5);
        }
        assert_eq!(game.attenuation, [0.0, 1.0, 0.0]);
        let [a0, a1, a2] = own.attenuation;
        let at = |d: f32| 1.0 / (a0 + a1 * d + a2 * d * d);
        assert!((at(0.0) - 1.0).abs() < 1e-6);
        assert!((at(reach) - 1.0 / 11.0).abs() < 1e-6);
        assert_eq!((own.range, own.position), (game.range, game.position));

        let mut pools = LightPools::new(1.0);
        let frame = Frame::new(Vec3::new(3.0, 0.0, 0.0), dereth_primitives::Quat::IDENTITY);
        pools.add_dungeon_static_from(&l, CellId(0x01AE_0100), &frame, Vec3::ZERO);
        pools.add_static_from(&l, CellId(0x01AE_0101), &frame, Vec3::ZERO);
        let (a, b) = (pools.statics[0], pools.statics[1]);
        assert_eq!(a.info, b.info, "the light itself is the game's either way");
        let (one, other) = if a.cell_id == CellId(0x01AE_0100) {
            (a, b)
        } else {
            (b, a)
        };
        assert_eq!(one.d3d.attenuation, own.attenuation);
        assert_eq!(other.d3d.attenuation, game.attenuation);
    }
}
