//! What the remaster draws only for a world converted from Asheron's Call 2, so that its content
//! looks as it was made to here too: its rooms in their own baked light ([`OwnRoomLight`]), its
//! dungeons' lights falling off on what stands in them as they do there ([`OwnFalloff`]), its
//! surfaces under their own detail pictures ([`OwnDetail`]), and its own dungeons and rooms left
//! to that light by the indoor lamps ([`lamps_for`]).
//!
//! The rest of what such a world carries reaches the remaster as the scene's own light inputs
//! already: its dungeons' ambient and fog, and the viewer's light in them, are the frame's
//! ([`crate::scene::RetailLight`]); its sky's colors by the hour are each sky object's tint
//! ([`crate::scene::SkyObject::tint`]); its particles' own sizes and fades are in what the scene
//! hands over of each particle.
//!
//! The scene names each of these only where the world's own records do. For every other room,
//! light and surface, and for every retail world, each is `None` or off, and nothing here changes
//! a pixel. Each place the remaster's drawing meets them is a single call into this module; the
//! shaders' side is `shaders/ac2_content.slang`.

use crate::assets::{Mesh, TextureKey};
use crate::render::lamps::LampSettings;
use crate::scene::{FrameDelta, Light, LightKind};

/// How a light of a converted world's own dungeon lights what stands in its reach, in place of
/// retail's intensity over the distance: its diffuse over `a0 + a1 d + a2 d^2`, `d` the distance.
/// The burn of the room's walls takes the light as retail's ([`Light`]'s own color, intensity and
/// falloff).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnFalloff {
    pub diffuse: [f32; 3],
    /// `[a0, a1, a2]`.
    pub attenuation: [f32; 3],
}

/// The kind a point light with its own falloff reaches the shaders as, after retail's point (1),
/// spot (2) and directional (3): `OWN_FALLOFF` in `shaders/ac2_content.slang`.
pub const OWN_FALLOFF_KIND: f32 = 4.0;

/// Light `l`'s four rows as the light pools hold them ([`crate::render::light::light_rows`]), with
/// its own falloff where it has one: its diffuse and [`OWN_FALLOFF_KIND`] in the second row, its
/// attenuation's constant in the third row's last value and the rest in the fourth's last two. A
/// light without one, as every retail light is, keeps its rows as they are.
pub fn own_falloff_rows(l: &Light, rows: &mut [[f32; 4]; 4]) {
    let Some(own) = l.own else {
        return;
    };
    if l.kind != LightKind::Point {
        return;
    }
    let [r, g, b] = own.diffuse;
    let [a0, a1, a2] = own.attenuation;
    rows[1] = [r, g, b, OWN_FALLOFF_KIND];
    rows[2][3] = a0;
    rows[3][2] = a1;
    rows[3][3] = a2;
}

/// A converted world's room's own light: the color the world's record gives each of the room's own
/// vertices, as Asheron's Call 2 baked every light the room lists into them. It is kept by each
/// vertex's place and normal in the room's piece's own space, bit for bit, which is how the
/// piece's mesh holds them, so the mesh's vertices find their colors whatever order it put them
/// in. It is the room's walls' baked light, in place of retail's burn of the static lights about
/// it; the ambient and the moving lights add to it as they add to the burn.
///
/// Where piece 2 of the room light lands (Asheron's Call 2's doubled light and facing term for its
/// own rooms), the shaders' `own_room_light` is where it applies.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OwnRoomLight {
    /// Each vertex's place and normal, as bits, and its color, in ascending order of place and
    /// normal; a place and normal given twice keeps its first color.
    vertices: Vec<([u32; 6], [u8; 3])>,
}

/// A place and normal as the bits of their six values.
fn bits(position: [f32; 3], normal: [f32; 3]) -> [u32; 6] {
    let [x, y, z] = position.map(f32::to_bits);
    let [a, b, c] = normal.map(f32::to_bits);
    [x, y, z, a, b, c]
}

impl OwnRoomLight {
    /// The light of a room whose own vertices stand at each place and normal given, with each
    /// one's color, in the room's own order.
    #[must_use]
    pub fn new(vertices: impl IntoIterator<Item = ([f32; 3], [f32; 3], [u8; 3])>) -> Self {
        let mut v: Vec<([u32; 6], [u8; 3])> = vertices
            .into_iter()
            .map(|(p, n, c)| (bits(p, n), c))
            .collect();
        // A stable sort keeps the room's order among equal places, so the first one stays.
        v.sort_by_key(|(k, _)| *k);
        v.dedup_by_key(|(k, _)| *k);
        Self { vertices: v }
    }

    /// The color of the room's vertex at `position` with `normal`; black where the room has none
    /// there, as a vertex no light reaches is.
    #[must_use]
    pub fn color(&self, position: [f32; 3], normal: [f32; 3]) -> [u8; 3] {
        let key = bits(position, normal);
        self.vertices
            .binary_search_by_key(&key, |(k, _)| *k)
            .map_or([0, 0, 0], |i| self.vertices[i].1)
    }

    /// One word for each vertex of the room's piece's `mesh`, in its order: the vertex's color,
    /// red in the lowest byte, then green, then blue (`own_room_light` in
    /// `shaders/ac2_content.slang`).
    #[must_use]
    pub fn words(&self, mesh: &Mesh) -> Vec<u8> {
        let mut out = Vec::with_capacity(mesh.vertices.len() * 4);
        for v in &mesh.vertices {
            let [r, g, b] = self.color(v.position, v.normal);
            out.extend_from_slice(&[r, g, b, 0xFF]);
        }
        out
    }
}

impl crate::render::scene::GpuScene {
    /// Write the own light of each of `block`'s rooms that has one into the room light pool, in
    /// one run: a word for each vertex of the room's piece's mesh, as `tables` hold it. The run,
    /// and each room's place in it (`None` for a room without its own light or whose piece is not
    /// held); an empty run for a block with none, as every retail block is.
    ///
    /// # Errors
    /// A buffer the device would not make or write.
    pub(crate) fn own_room_lights(
        &mut self,
        d: &mut dereth_gfx::Device,
        tables: &crate::assets::AssetTables,
        block: &crate::scene::Block,
    ) -> Result<(std::ops::Range<u32>, Vec<Option<u32>>), dereth_gfx::Error> {
        let mut words = Vec::new();
        let mut at = Vec::with_capacity(block.rooms.len());
        for room in &block.rooms {
            let mesh = room.own_light.as_ref().and_then(|light| {
                let key = crate::assets::MeshKey::CellPiece(crate::assets::CellPieceKey {
                    environment: room.environment,
                    structure: room.structure,
                });
                Some((light, tables.mesh(key)?))
            });
            at.push(mesh.map(|(light, mesh)| {
                let start = u32::try_from(words.len() / 4).unwrap_or(u32::MAX);
                words.extend(light.words(mesh));
                start
            }));
        }
        if words.is_empty() {
            return Ok((0..0, vec![None; block.rooms.len()]));
        }
        let run = self
            .room_light
            .take(d, u32::try_from(words.len() / 4).unwrap_or(u32::MAX))?;
        self.room_light.write(d, run.start, &words)?;
        let at = at.into_iter().map(|a| a.map(|a| run.start + a)).collect();
        Ok((run, at))
    }
}

/// Where a room's instance row keeps the place of its own light's words in the room light pool:
/// the eighth row's third value, as a word, one more than the place (0 for a room without its own
/// light, as every retail room is). `own_light_at` in `shaders/ac2_content.slang` reads it.
const OWN_LIGHT_WORD: usize = 7 * 16 + 8;

/// Write into a room's instance row that its own light's words start at `at` in the room light
/// pool.
pub fn own_light_row(row: &mut [u8], at: u32) {
    if let Some(w) = row.get_mut(OWN_LIGHT_WORD..OWN_LIGHT_WORD + 4) {
        w.copy_from_slice(&at.saturating_add(1).to_le_bytes());
    }
}

/// A surface's own detail picture, where a converted world's record names one: the picture, and
/// how many times it repeats across one repeat of the surface's own. It is laid on by a signed
/// add, before the light, in place of the class detail the surface's item takes (a room's walls
/// the rooms', everything else the buildings'), while that class detail is drawn; a placed
/// object's surface takes it too, where retail details no object.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnDetail {
    pub picture: TextureKey,
    pub tiling: f32,
}

/// The second row of a material's entry in the maps table: its own detail picture's place in the
/// texture table (`NONE` while it is not held) and its tiling, or `NONE` for a material without
/// one. `own_detail` in `shaders/ac2_content.slang` reads it.
#[must_use]
pub fn own_detail_row(
    detail: Option<&OwnDetail>,
    picture: impl Fn(&TextureKey) -> u32,
) -> [u32; 4] {
    const NONE: u32 = u32::MAX;
    match detail {
        Some(d) => [picture(&d.picture), d.tiling.to_bits(), 0, 0],
        None => [NONE, 1.0f32.to_bits(), 0, 0],
    }
}

/// What the lamps light this frame: what `settings` asks, but nothing indoors while the viewer
/// stands in a converted world's own dungeon or room ([`crate::scene::RetailLight::own_indoors`]),
/// which its own light lights as it was made to.
#[must_use]
pub fn lamps_for(settings: LampSettings, frame: &FrameDelta) -> LampSettings {
    LampSettings {
        indoor: settings.indoor && !frame.light.own_indoors,
        ..settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Vertex;

    fn point(own: Option<OwnFalloff>) -> Light {
        Light {
            kind: LightKind::Point,
            cell: 0x01AE_0100,
            position: glam::Vec3::new(1.0, 2.0, 3.0),
            direction: glam::Vec3::ZERO,
            color: [1.0, 0.5, 0.25],
            intensity: 2.0,
            falloff: 6.0,
            cone_angle: 0.0,
            own,
        }
    }

    /// Behaviour: rendering.converted-content.the-remaster-lights-what-stands-in-a-worlds-own-dungeon-by-its-own-falloff
    /// A light of a world's own dungeon reaches the shaders as the fourth kind, with its own
    /// diffuse and attenuation; retail's color, intensity and falloff, which the room's burn
    /// reads, stay where they were; and a light without its own falloff keeps every row bit for
    /// bit.
    #[test]
    fn a_dungeons_own_light_reaches_the_shaders_with_its_own_falloff_and_retails_keep_their_rows() {
        let plain = crate::render::light::light_rows(&crate::scene::RetailLight {
            lights: vec![point(None)],
            ..Default::default()
        });
        assert_eq!(
            plain.0,
            vec![
                [1.0, 2.0, 3.0, 9.0].map(f32::to_bits),
                [2.0, 1.0, 0.5, 1.0].map(f32::to_bits),
                [1.0, 0.5, 0.25, 0.0].map(f32::to_bits),
                [2.0, 6.0, 0.0, 0.0].map(f32::to_bits),
            ],
            "a retail light's rows as they always were"
        );
        let own = crate::render::light::light_rows(&crate::scene::RetailLight {
            lights: vec![point(Some(OwnFalloff {
                diffuse: [0.8, 0.4, 0.2],
                attenuation: [1.0, 0.0, 10.0 / 36.0],
            }))],
            ..Default::default()
        });
        assert_eq!(own.0[0], plain.0[0], "where it is and its reach");
        assert_eq!(
            own.0[1],
            [0.8, 0.4, 0.2, OWN_FALLOFF_KIND].map(f32::to_bits)
        );
        assert_eq!(own.0[2], [1.0, 0.5, 0.25, 1.0].map(f32::to_bits));
        assert_eq!(own.0[3], [2.0, 6.0, 0.0, 10.0 / 36.0].map(f32::to_bits));
    }

    /// Behaviour: rendering.converted-content.the-remaster-gives-a-worlds-own-room-its-own-light
    /// Each vertex of a room's piece takes the color its room's record gives the room's own
    /// vertex at its place and normal, bit for bit, whatever order the mesh holds them in; a
    /// vertex the room has none for is black, and a place given twice keeps its first color.
    #[test]
    fn a_rooms_mesh_takes_each_vertex_its_own_color_by_place_and_normal() {
        let up = [0.0, 0.0, 1.0];
        let east = [1.0, 0.0, 0.0];
        let light = OwnRoomLight::new([
            ([0.0, 0.0, 0.0], up, [10, 20, 30]),
            ([4.0, 0.0, 0.0], up, [40, 50, 60]),
            ([4.0, 0.0, 0.0], east, [70, 80, 90]),
            ([0.0, 0.0, 0.0], up, [1, 1, 1]),
        ]);
        let v = |position: [f32; 3], normal: [f32; 3]| Vertex {
            position,
            normal,
            uv: [0.0, 0.0],
        };
        let mesh = Mesh {
            vertices: vec![
                v([4.0, 0.0, 0.0], east),
                v([0.0, 0.0, 0.0], up),
                v([4.0, 0.0, 0.0], up),
                v([9.0, 9.0, 9.0], up),
                v([-0.0, 0.0, 0.0], up),
            ],
            ..Mesh::default()
        };
        assert_eq!(
            light.words(&mesh),
            [
                [70, 80, 90, 0xFF],
                [10, 20, 30, 0xFF],
                [40, 50, 60, 0xFF],
                [0, 0, 0, 0xFF],
                [0, 0, 0, 0xFF],
            ]
            .concat(),
            "each vertex its room's color for its place and normal, bit for bit"
        );
        let mut row = vec![0u8; 128];
        own_light_row(&mut row, 41);
        assert_eq!(&row[120..124], &42u32.to_le_bytes());
        assert!(row[..120].iter().chain(&row[124..]).all(|&b| b == 0));
    }

    /// Behaviour: rendering.converted-content.the-remaster-leaves-a-worlds-own-dungeon-to-its-own-light
    /// While the viewer stands in a converted world's own dungeon or room, the indoor lamps
    /// light nothing and the outdoor lamps are as asked; anywhere else both are as asked.
    #[test]
    fn the_indoor_lamps_leave_a_worlds_own_dungeon_to_its_own_light() {
        let both = LampSettings {
            indoor: true,
            outdoor: true,
        };
        let mut frame = FrameDelta::default();
        assert_eq!(lamps_for(both, &frame), both);
        frame.light.own_indoors = true;
        assert_eq!(
            lamps_for(both, &frame),
            LampSettings {
                indoor: false,
                outdoor: true,
            }
        );
        assert_eq!(lamps_for(LampSettings::OFF, &frame), LampSettings::OFF);
    }

    /// Behaviour: rendering.converted-content.the-remaster-details-a-worlds-own-surface-by-its-own-picture
    /// A material's own detail row names its picture's place and its tiling; a material without
    /// one names none.
    #[test]
    fn a_materials_own_detail_row_names_its_picture_and_tiling() {
        let d = OwnDetail {
            picture: TextureKey::Dat {
                picture: 0x0500_1786,
                palette: 0,
            },
            tiling: 10.0,
        };
        assert_eq!(
            own_detail_row(Some(&d), |_| 7),
            [7, 10.0f32.to_bits(), 0, 0]
        );
        assert_eq!(
            own_detail_row(None, |_| 7),
            [u32::MAX, 1.0f32.to_bits(), 0, 0]
        );
    }
}
