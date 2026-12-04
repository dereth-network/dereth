//! A converted world's rooms in their own light: a room the world's room light names
//! ([`dereth_assets::ac2_content::room_light`]) takes the color the record gives each of its
//! vertices, as Asheron's Call 2 baked every light the room lists, in place of the game's burn of
//! the nearest few lights about the player. Every other room is burned as the game burns it.

use super::super::*;
use dereth_assets::ac2_content::room_light::RoomLights;

/// How much a room's draw doubles its lit colour by: a room its world lights itself
/// ([`EnvCellDraw::own_light`]) doubles it as Asheron's Call 2's stages do; every other room
/// leaves it as it is (0).
pub(crate) fn light_scale(own_light: bool) -> f32 {
    if own_light {
        dereth_world_render::ac2_content::ROOM_LIGHT_SCALE
    } else {
        0.0
    }
}

/// A vertex's place and normal as the room's meshes hold them, bit for bit.
/// The scale an object's lit color takes ([`dereth_world_render::ac2_content::OBJECT_LIGHT_SCALE`])
/// when what lights it is a converted world's dungeon (one of `lights` is a dungeon's own): Asheron's
/// Call 2 doubles the light of what stands in a room as it doubles the room's. 0 (taken as 1) for
/// every other draw.
pub(crate) fn object_light_scale(lights: &[dereth_world_render::lighting::D3dLight]) -> f32 {
    if lights
        .iter()
        .any(|l| l.light_type == dereth_world_render::ac2_content::D3DLIGHT_DUNGEON_POINT)
    {
        dereth_world_render::ac2_content::OBJECT_LIGHT_SCALE
    } else {
        0.0
    }
}

type Place = ([u32; 3], [u32; 3]);

/// Light room `cell` (its own vertices `vertices`, placed in the block by `frame`) from `record`, when the
/// record names it: each mesh vertex takes the color of the room's own vertex it was made from,
/// found by its place and normal, which the meshes hold exactly as the room's vertices placed by
/// `frame`. A mesh vertex the record gives no color is black, as an unlit room's are. Whether the
/// room was lit so; the game's burn leaves such a room be.
pub(crate) fn light_room<'a>(
    meshes: impl Iterator<Item = &'a mut Vec<u8>>,
    record: Option<&RoomLights>,
    cell: u32,
    vertices: &[dereth_assets::SwVertex],
    frame: &Frame,
) -> bool {
    let Some(own) = record.and_then(|r| r.of(cell)) else {
        return false;
    };
    let rot = dereth_terrain::math::l2g(frame.rotation);
    let bits = |v: Vec3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
    let mut colors: std::collections::BTreeMap<Place, [u8; 3]> = std::collections::BTreeMap::new();
    for (i, v) in vertices.iter().enumerate() {
        let p = dereth_terrain::math::localtoglobal(frame, v.position);
        let n = dereth_terrain::math::localtoglobalvec(rot, v.normal);
        let c = own.get(i).copied().unwrap_or([0, 0, 0]);
        colors.entry((bits(p), bits(n))).or_insert(c);
    }
    for m in meshes {
        for v in m.as_chunks_mut::<OBJECT_VERTEX_STRIDE>().0 {
            let f = |o: usize| u32::from_le_bytes([v[o], v[o + 1], v[o + 2], v[o + 3]]);
            let place = ([f(0), f(4), f(8)], [f(12), f(16), f(20)]);
            let [r, g, b] = colors.get(&place).copied().unwrap_or([0, 0, 0]);
            let o = OBJECT_DIFFUSE_OFFSET;
            // Little-endian `0xAARRGGBB`: B, G, R, A in memory; the alpha stays as the bake set it.
            v[o] = b;
            v[o + 1] = g;
            v[o + 2] = r;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_assets::ac2_content::room_light::{RoomCell, RoomLight};

    /// Behaviour: rendering.lighting.a-worlds-room-light-lights-its-own-rooms
    /// Only a room its world lights itself doubles its lit color; every other room's draw leaves
    /// it as it is.
    #[test]
    fn only_a_room_its_world_lights_doubles_its_light() {
        assert_eq!(light_scale(true), 2.0);
        assert_eq!(light_scale(false), 0.0);
    }

    /// Behaviour: rendering.lighting.a-worlds-own-dungeon-lights-what-stands-in-it-by-its-own-falloff
    /// What stands in a converted dungeon, lit by its lights, doubles its lit color; an object
    /// lit by the game's lights alone, or by none, leaves it as it is.
    #[test]
    fn only_what_a_converted_dungeon_lights_doubles_its_light() {
        use dereth_world_render::ac2_content::dungeon_hardware_light;
        use dereth_world_render::lighting::{config_hardware_light, LightInfo};
        let point = LightInfo {
            falloff: 6.0,
            ..LightInfo::default()
        };
        assert_eq!(object_light_scale(&[]), 0.0);
        assert_eq!(object_light_scale(&[config_hardware_light(&point)]), 0.0);
        let mixed = [
            config_hardware_light(&point),
            dungeon_hardware_light(&point),
        ];
        assert_eq!(object_light_scale(&mixed), 2.0);
    }

    /// Behaviour: rendering.lighting.a-worlds-room-light-lights-its-own-rooms
    /// A room the record names takes its vertices' own colors wherever the meshes hold them, by
    /// place and normal, placed by the room's frame; a room it does not name is left to the game's
    /// burn, untouched.
    #[test]
    fn a_named_room_takes_its_vertices_own_colors_and_another_is_left_to_the_burn() {
        use dereth_assets::SwVertex;
        let vertex = |id: i16, p: Vec3, n: Vec3| SwVertex {
            id,
            position: p,
            normal: n,
            uvs: vec![(0.0, 0.0)],
        };
        let vertices = vec![
            vertex(0, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            vertex(1, Vec3::new(4.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            vertex(2, Vec3::new(4.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)),
        ];
        let frame = Frame::new(
            Vec3::new(10.0, 20.0, 1.0),
            dereth_primitives::Quat::new(
                std::f32::consts::FRAC_1_SQRT_2,
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
            ),
        );
        // One mesh vertex for each room vertex, placed as the mesh builder places them, then one
        // the room does not hold.
        let rot = dereth_terrain::math::l2g(frame.rotation);
        let mut bytes = Vec::new();
        for v in vertices
            .iter()
            .map(|v| (v.position, v.normal))
            .chain([(Vec3::new(9.0, 9.0, 9.0), Vec3::new(0.0, 1.0, 0.0))])
        {
            let p = dereth_terrain::math::localtoglobal(&frame, v.0);
            let n = dereth_terrain::math::localtoglobalvec(rot, v.1);
            for x in [p.x, p.y, p.z, n.x, n.y, n.z] {
                bytes.extend_from_slice(&x.to_le_bytes());
            }
            bytes.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            bytes.extend_from_slice(&[0; 8]);
        }
        assert_eq!(bytes.len(), 4 * OBJECT_VERTEX_STRIDE);
        // A world's one record of every room, as older worlds carry it, and its records by block
        // light the room alike.
        let cells = [RoomCell {
            cell: 0xFEF1_0101,
            colors: vec![[10, 20, 30], [40, 50, 60], [70, 80, 90]],
        }];
        let whole = RoomLight::decode(&RoomLight::encode(&cells))
            .map(RoomLights::whole)
            .expect("the record reads");
        let blocks = RoomLight::encode_blocks(&cells);
        let by_block = RoomLights::by_block(Box::new(move |id| {
            blocks
                .iter()
                .find(|(b, _)| *b == id)
                .map(|(_, r)| r.clone())
        }));
        for record in [&whole, &by_block] {
            lights_the_named_room(record, &bytes, &vertices, &frame);
        }
        assert!(!light_room(
            [bytes.clone()].iter_mut(),
            None,
            0xFEF1_0101,
            &vertices,
            &frame
        ));
    }

    /// [`light_room`] by `record`, which names room `0xFEF1_0101` alone, on meshes `bytes` of the
    /// room `vertices` placed by `frame` and one vertex more.
    fn lights_the_named_room(
        record: &RoomLights,
        bytes: &[u8],
        vertices: &[dereth_assets::SwVertex],
        frame: &Frame,
    ) {
        let mut meshes = [bytes.to_vec()];
        assert!(light_room(
            meshes.iter_mut(),
            Some(record),
            0xFEF1_0101,
            vertices,
            frame
        ));
        let diffuse: Vec<[u8; 4]> = meshes[0]
            .as_chunks::<OBJECT_VERTEX_STRIDE>()
            .0
            .iter()
            .map(|v| {
                let o = OBJECT_DIFFUSE_OFFSET;
                [v[o], v[o + 1], v[o + 2], v[o + 3]]
            })
            .collect();
        assert_eq!(
            diffuse,
            vec![
                [30, 20, 10, 0xFF],
                [60, 50, 40, 0xFF],
                [90, 80, 70, 0xFF],
                [0, 0, 0, 0xFF]
            ],
            "each vertex its own color, B G R, by place and normal; the alpha as it was"
        );
        // Another room is the game's burn's, as is every room of a world without the record.
        let mut other = [bytes.to_vec()];
        assert!(!light_room(
            other.iter_mut(),
            Some(record),
            0xFEF1_0102,
            vertices,
            frame
        ));
        assert_eq!(other[0], bytes);
    }
}
