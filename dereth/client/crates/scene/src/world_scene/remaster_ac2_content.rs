//! A converted world's records as the remaster takes them: its rooms' own light, its dungeons'
//! lights' own falloff, its surfaces' own detail, and where its own light lights the viewer.
//! Each is handed over only where the world's records name what it changes; for every other room,
//! light and surface, and for every retail world, the remaster is handed exactly what it was.
//! What the remaster does with each is its own `ac2_content`'s.

use std::sync::Arc;

use dereth_assets::ac2_content::room_light::RoomLights;
use dereth_assets::ac2_content::surface_detail::SurfaceDetail;
use dereth_primitives::DataId;
use dereth_remaster::ac2_content::{OwnDetail, OwnFalloff, OwnRoomLight};
use dereth_remaster::assets::{MaterialMaps, TextureKey};
use dereth_world_render::ac2_content::D3DLIGHT_DUNGEON_POINT;
use dereth_world_render::lighting::RenderLight;

use super::ac2_content::Ac2Content;

/// Whether a card is a converted land's own (`CD-ac2-glow-layer`), whose additive surfaces the
/// remaster adds to the finished frame in display values, as the classic look adds them, past its
/// linear light and its smoothing. Every retail card, and a world's own, is drawn as any other.
pub(crate) fn glows_apart(gfx: u32) -> bool {
    dereth_assets::ac2_content::is_converted_gfxobj(DataId(gfx))
}

/// How a light of the pools lights what stands in its reach, where it is a light of a world's own
/// dungeon, which the pools gave the dungeon's own falloff
/// ([`dereth_world_render::ac2_content::dungeon_hardware_light`]): its diffuse and attenuation as
/// the hardware takes them. `None` for every other light.
pub(crate) fn own_falloff(l: &RenderLight) -> Option<OwnFalloff> {
    (l.d3d.light_type == D3DLIGHT_DUNGEON_POINT).then_some(OwnFalloff {
        diffuse: l.d3d.diffuse,
        attenuation: l.d3d.attenuation,
    })
}

/// A room's own light as the remaster takes it ([`room_own_light`]).
pub(crate) type RoomOwnLight = Option<Arc<OwnRoomLight>>;

/// Room `cell`'s own light, where `record` names it: each of its own vertices (`vertices`, in the
/// room's piece's own space) with the color the record gives it, black where it gives none.
/// `None` for a room the record does not name, and in a world without it.
pub(crate) fn room_own_light(
    record: Option<&RoomLights>,
    cell: u32,
    vertices: &[dereth_assets::SwVertex],
) -> RoomOwnLight {
    let colors = record?.of(cell)?;
    Some(Arc::new(OwnRoomLight::new(
        vertices.iter().enumerate().map(|(i, v)| {
            (
                [v.position.x, v.position.y, v.position.z],
                [v.normal.x, v.normal.y, v.normal.z],
                colors.get(i).copied().unwrap_or([0, 0, 0]),
            )
        }),
    )))
}

/// Whether the viewer in `cell` stands where the world's own light lights it: in a dungeon its
/// dungeon light names, or a room its room light names. Never outdoors, nor in a world without
/// them.
pub(crate) fn own_indoors(ac2: &Ac2Content, cell: Option<u32>) -> bool {
    cell.is_some_and(|c| {
        ac2.dungeon_at(c).is_some() || ac2.room_light.as_ref().is_some_and(|r| r.names(c))
    })
}

/// A surface's maps with its own detail, where `record` names `surface`: its picture, read as
/// the region's detail pictures are, and its tiling across the surface. A surface with no maps of
/// its own takes maps that change nothing else. Every other surface's maps are as they were.
pub(crate) fn own_detail(
    record: Option<&SurfaceDetail>,
    surface: u32,
    maps: Option<MaterialMaps>,
) -> Option<MaterialMaps> {
    let Some(e) = record.and_then(|r| r.of(DataId(surface))) else {
        return maps;
    };
    let detail = OwnDetail {
        picture: TextureKey::Dat {
            picture: e.texture.0,
            palette: 0,
        },
        tiling: e.tiling[0],
    };
    Some(MaterialMaps {
        detail: Some(detail),
        ..maps.unwrap_or(MaterialMaps {
            normal: None,
            orm: None,
            normal_scale: 1.0,
            roughness: 1.0,
            detail: None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_assets::ac2_content::dungeon_light::{DungeonLight, DungeonLook};
    use dereth_assets::ac2_content::room_light::{RoomCell, RoomLight};
    use dereth_assets::ac2_content::surface_detail::{DetailBlend, SurfaceDetailEntry};
    use dereth_primitives::{CellId, Frame, Quat, Vec3};
    use dereth_world_render::lighting::{LightInfo, LightPools};

    /// Behaviour: rendering.converted-content.the-remaster-lights-what-stands-in-a-worlds-own-dungeon-by-its-own-falloff
    /// A static light of a world's own dungeon reaches the remaster with the falloff the pools gave
    /// it; the same light anywhere else, and the viewer's, reach it with none.
    #[test]
    fn a_dungeons_own_light_reaches_the_remaster_with_its_own_falloff() {
        let info = LightInfo {
            color: [1.0, 0.5, 0.25],
            intensity: 0.8 * dereth_assets::ac2_content::dungeon_light::LIGHT_STRENGTH * 36.0,
            falloff: 6.0,
            ..LightInfo::default()
        };
        let frame = Frame::new(Vec3::new(3.0, 0.0, 0.0), Quat::IDENTITY);
        let mut pools = LightPools::new(1.0);
        pools.add_dungeon_static_from(&info, CellId(0x01AE_0100), &frame, Vec3::ZERO);
        pools.add_static_from(&info, CellId(0x01AE_0101), &frame, Vec3::ZERO);
        let (own, game): (Vec<_>, Vec<_>) = pools
            .statics
            .iter()
            .partition(|l| l.cell_id == CellId(0x01AE_0100));
        let o = own_falloff(own[0]).expect("the dungeon's light has its own falloff");
        assert_eq!(o.attenuation, own[0].d3d.attenuation);
        // The color as the pool rounds it, at the light's own strength.
        for k in 0..3 {
            assert!(
                (o.diffuse[k] - own[0].info.color[k] * 0.8).abs() < 1e-5,
                "{o:?}"
            );
        }
        assert!(own_falloff(game[0]).is_none());
    }

    /// Behaviour: rendering.converted-content.the-remaster-gives-a-worlds-own-room-its-own-light
    /// A room the record names hands the remaster each of its vertices' colors by place and normal;
    /// a room it does not name, and every room of a world without it, hands it none.
    #[test]
    fn a_named_room_hands_the_remaster_its_vertices_own_colors() {
        let vertex = |p: Vec3, n: Vec3| dereth_assets::SwVertex {
            id: 0,
            position: p,
            normal: n,
            uvs: vec![(0.0, 0.0)],
        };
        let vertices = vec![
            vertex(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            vertex(Vec3::new(4.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)),
            vertex(Vec3::new(4.0, 4.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        ];
        let record = RoomLight::decode(&RoomLight::encode(&[RoomCell {
            cell: 0xFEF1_0101,
            colors: vec![[10, 20, 30], [40, 50, 60]],
        }]))
        .map(RoomLights::whole)
        .expect("the record reads");
        let own = room_own_light(Some(&record), 0xFEF1_0101, &vertices).expect("named");
        assert_eq!(own.color([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]), [10, 20, 30]);
        assert_eq!(own.color([4.0, 0.0, 0.0], [1.0, 0.0, 0.0]), [40, 50, 60]);
        assert_eq!(
            own.color([4.0, 4.0, 0.0], [0.0, 1.0, 0.0]),
            [0, 0, 0],
            "a vertex past the record's colors is black"
        );
        assert!(room_own_light(Some(&record), 0xFEF1_0102, &vertices).is_none());
        assert!(room_own_light(None, 0xFEF1_0101, &vertices).is_none());
    }

    /// Behaviour: rendering.converted-content.the-remaster-leaves-a-worlds-own-dungeon-to-its-own-light
    /// The viewer stands in the world's own light in a dungeon its dungeon light names or a room
    /// its room light names; nowhere else, never outdoors, and nowhere in a world without them.
    #[test]
    fn the_viewer_is_in_its_own_light_only_where_the_world_names_the_room() {
        let ac2 = Ac2Content {
            dungeon_light: Some(DungeonLight {
                dungeons: vec![DungeonLook {
                    first: 0xFE40_0100,
                    last: 0xFE40_0180,
                    ambient: [0.1; 3],
                    fog: None,
                }],
            }),
            room_light: Some(Arc::new(
                RoomLight::decode(&RoomLight::encode(&[RoomCell {
                    cell: 0xA9B4_0105,
                    colors: vec![[1, 2, 3]],
                }]))
                .map(RoomLights::whole)
                .expect("the record reads"),
            )),
            ..Ac2Content::default()
        };
        assert!(own_indoors(&ac2, Some(0xFE40_0120)));
        assert!(own_indoors(&ac2, Some(0xA9B4_0105)));
        for cell in [
            None,
            Some(0xA9B4_0106),
            Some(0xFE40_0181),
            Some(0xFE40_0021),
        ] {
            assert!(!own_indoors(&ac2, cell), "{cell:?}");
        }
        assert!(!own_indoors(&Ac2Content::default(), Some(0xFE40_0120)));
    }

    /// Behaviour: rendering.converted-content.the-remaster-details-a-worlds-own-surface-by-its-own-picture
    /// A surface the record names takes its own detail picture and tiling in its maps, beside any
    /// maps it had; maps that had none change nothing else; every other surface's maps are as
    /// they were.
    #[test]
    fn a_named_surface_takes_its_own_detail_in_its_maps() {
        let record = SurfaceDetail {
            entries: vec![SurfaceDetailEntry {
                surface: DataId(0x0800_1234),
                texture: DataId(0x0500_1786),
                tiling: [8.0, 8.0],
                blend: DetailBlend::SignedAdd,
            }],
        };
        let detail = Some(OwnDetail {
            picture: TextureKey::Dat {
                picture: 0x0500_1786,
                palette: 0,
            },
            tiling: 8.0,
        });
        let plain = own_detail(Some(&record), 0x0800_1234, None).expect("maps");
        assert_eq!(
            plain,
            MaterialMaps {
                normal: None,
                orm: None,
                normal_scale: 1.0,
                roughness: 1.0,
                detail: detail.clone(),
            }
        );
        let packed = MaterialMaps {
            normal: Some(TextureKey::Solid(1)),
            orm: None,
            normal_scale: 0.5,
            roughness: 0.25,
            detail: None,
        };
        let with = own_detail(Some(&record), 0x0800_1234, Some(packed.clone())).expect("maps");
        assert_eq!(
            with,
            MaterialMaps {
                detail,
                ..packed.clone()
            }
        );
        assert_eq!(own_detail(Some(&record), 0x0800_1235, None), None);
        assert_eq!(
            own_detail(None, 0x0800_1234, Some(packed.clone())),
            Some(packed)
        );
    }
}
