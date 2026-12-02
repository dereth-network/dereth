//! A converted world's dungeons in their own light: the ambient, the fog (or none) and the viewer's
//! light a dungeon the world's dungeon light names is drawn with
//! ([`dereth_assets::ac2_content::dungeon_light`]). Every other dungeon is lit as the game lights it.

use dereth_assets::ac2_content::dungeon_light::DungeonLook;
use dereth_world_render::ac2_content::{
    DUNGEON_AMBIENT_SCALE, DUNGEON_VIEWER_LIGHT, DUNGEON_VIEWER_LIGHT_INTENSITY,
};
use dereth_world_render::lighting::{viewer_light, LightInfo};

/// The ambient a dungeon the world names is lit by: its own ([`DUNGEON_AMBIENT_SCALE`]), in place
/// of the game's white indoor ambient.
pub(crate) fn dungeon_ambient(look: &DungeonLook) -> [f32; 3] {
    look.ambient.map(|c| c * DUNGEON_AMBIENT_SCALE)
}

/// The fog a dungeon the world names is drawn in while the player is inside, as the device's fog
/// state: its own (its color, and where it starts and is whole), or, for a dungeon whose record
/// names none, no fog at all, as Asheron's Call 2 draws such a dungeon; in place of the hour's
/// fog, `hour`.
pub(crate) fn dungeon_fog(
    look: &DungeonLook,
    hour: dereth_render::camera::FogParams,
) -> dereth_render::camera::FogParams {
    own_fog(look).unwrap_or(dereth_render::camera::FogParams {
        enabled: false,
        ..hour
    })
}

/// A dungeon's own fog, as the device's fog state; `None` for a dungeon whose record names none.
fn own_fog(look: &DungeonLook) -> Option<dereth_render::camera::FogParams> {
    let f = look.fog?;
    let byte = |c: f32| {
        // LINT-OK: clamped to 0..=255 before the cast.
        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        {
            dereth_primitives::num::to_i32((c * 255.0).round()).clamp(0, 255) as u32
        }
    };
    Some(dereth_render::camera::FogParams {
        color: 0xFF00_0000 | (byte(f.color[0]) << 16) | (byte(f.color[1]) << 8) | byte(f.color[2]),
        near: f.near,
        far: f.far,
        enabled: true,
    })
}

/// The viewer light in a dungeon the world names: the game's, at
/// [`DUNGEON_VIEWER_LIGHT_INTENSITY`], or none ([`DUNGEON_VIEWER_LIGHT`]).
pub(crate) fn dungeon_viewer_light(has_player: bool) -> LightInfo {
    LightInfo {
        intensity: if DUNGEON_VIEWER_LIGHT {
            DUNGEON_VIEWER_LIGHT_INTENSITY
        } else {
            0.0
        },
        ..viewer_light(has_player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_assets::ac2_content::dungeon_light::{DungeonFog, DungeonLight};

    fn light() -> DungeonLight {
        DungeonLight {
            dungeons: vec![
                DungeonLook {
                    first: 0xFE40_0100,
                    last: 0xFE40_0180,
                    ambient: [0.08, 0.13, 0.21],
                    fog: None,
                },
                DungeonLook {
                    first: 0xFD0A_0100,
                    last: 0xFD0A_01C0,
                    ambient: [0.09, 0.18, 0.09],
                    fog: Some(DungeonFog {
                        color: [0.4, 0.4, 0.0],
                        near: 10.0,
                        far: 110.0,
                    }),
                },
            ],
        }
    }

    /// Behaviour: rendering.lighting.a-worlds-dungeon-light-lights-its-own-dungeons
    #[test]
    fn a_worlds_own_dungeon_is_lit_by_its_own_ambient_and_fog_without_the_viewers_light() {
        let content = super::super::Ac2Content {
            dungeon_light: Some(light()),
            ..Default::default()
        };
        let vault = content.dungeon_at(0xFE40_0120).expect("the vault is named");
        let ambient = dungeon_ambient(vault);
        for (got, want) in ambient.iter().zip([0.08, 0.13, 0.21]) {
            assert!((got - want).abs() < 1e-6, "{ambient:?}");
        }
        let hour = dereth_render::camera::FogParams {
            color: 0xFFB4_9A91,
            near: -94.0,
            far: 949.0,
            enabled: true,
        };
        assert!(
            !dungeon_fog(vault, hour).enabled,
            "a dungeon whose record names no fog draws none, in place of the hour's"
        );
        let pens = content.dungeon_at(0xFD0A_0150).expect("the pens are named");
        let fog = dungeon_fog(pens, hour);
        assert!(fog.enabled);
        assert_eq!(fog.color, 0xFF66_6600);
        assert_eq!((fog.near, fog.far), (10.0, 110.0));
        let viewer = dungeon_viewer_light(true);
        assert_eq!(
            viewer.intensity,
            if DUNGEON_VIEWER_LIGHT {
                DUNGEON_VIEWER_LIGHT_INTENSITY
            } else {
                0.0
            }
        );
        assert_eq!(
            viewer.falloff,
            viewer_light(true).falloff,
            "only the intensity changes"
        );
    }

    /// Behaviour: rendering.lighting.a-dungeon-the-world-names-no-light-for-is-lit-as-the-games
    #[test]
    fn a_dungeon_without_its_own_light_is_named_by_no_record() {
        let content = super::super::Ac2Content {
            dungeon_light: Some(light()),
            ..Default::default()
        };
        // Another block's dungeon, a cell past the named ones, a named block's land, and every
        // cell of a world without the record, have no dungeon of their own, so the game lights
        // them.
        for cell in [0x0123_0150, 0xFE40_0181, 0xFE40_0021] {
            assert!(content.dungeon_at(cell).is_none(), "{cell:#010X}");
        }
        assert!(super::super::Ac2Content::default()
            .dungeon_at(0xFE40_0120)
            .is_none());
    }
}
