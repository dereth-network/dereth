//! AC2's rooms' own light, baked as Asheron's Call 2 bakes it: every light a block's light record
//! lists for a room's vertices, each falling off over `1 + 10 d² / R²` with no cut-off, into the
//! color of each of the room's vertices. The converted world carries it
//! ([`dereth_assets::ac2_content::room_light`]) in place of the game's burn of its nearest lights.

use std::collections::BTreeMap;

use auberean_assets::mesh::CellMesh;
use auberean_world::inside::{BlockLights, CellVertex};
use auberean_world::math::Mat4;
use auberean_world::records::WorldRecords;
use dereth_assets::ac2_content::room_light::RoomCell;

/// The light of each of `cells` (an AC2 room, `XXYYLLLL`, and the AC1 cell it became), as AC2
/// bakes it when the room is made ready: each vertex's color, kept to a byte, in the order of the
/// AC2 mesh's own vertices (the converted room's first vertices). A room whose mesh or record will
/// not read is left out.
#[must_use]
pub fn bake(wr: &WorldRecords, cells: &[(u32, u32)]) -> Vec<RoomCell> {
    let mut by_block: BTreeMap<(i32, i32), Vec<(u32, u32)>> = BTreeMap::new();
    for &(ac2, ac1) in cells {
        let [bx, by, _, _] = ac2.to_be_bytes();
        let (x, y) = (i32::from(bx), i32::from(by));
        by_block.entry((x, y)).or_default().push((ac2, ac1));
    }
    let mut out: Vec<RoomCell> = Vec::new();
    for ((x, y), rooms) in by_block {
        let Some(lights) = BlockLights::of(wr, x, y) else {
            continue;
        };
        for (ac2, ac1) in rooms {
            let Ok(low) = u16::try_from(ac2 & 0xFFFF) else {
                continue;
            };
            let Some(cell) = wr.cell(x, y, low) else {
                continue;
            };
            let Some(cm) = wr.get::<CellMesh>(cell.mesh.0) else {
                continue;
            };
            let Some(attrs) = cm.mesh.vertices.attributes() else {
                continue;
            };
            let vertices: Vec<CellVertex> = attrs
                .iter()
                .map(|v| CellVertex {
                    position: v.position,
                    normal: v
                        .normal
                        .unwrap_or(auberean_primitives::Vec3::new(0.0, 0.0, 1.0)),
                    tangent_s: auberean_primitives::Vec3::new(0.0, 0.0, 0.0),
                    tangent_t: auberean_primitives::Vec3::new(0.0, 0.0, 0.0),
                })
                .collect();
            let frame = Mat4::from_parts(
                cell.frame.origin,
                cell.frame.rotation,
                auberean_primitives::Vec3::new(1.0, 1.0, 1.0),
            );
            let bake = lights.cell_bake(ac2, &frame, &vertices, None);
            out.push(RoomCell {
                cell: ac1,
                colors: bake.color.iter().map(|c| c.map(byte)).collect(),
            });
        }
    }
    out.sort_by_key(|c| c.cell);
    out.dedup_by_key(|c| c.cell);
    out
}

/// A color channel from 0 to 1 as a byte, truncated as AC2 keeps it.
fn byte(c: f32) -> u8 {
    // LINT-OK: clamped to 0..=255 before the cast.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        (c.clamp(0.0, 1.0) * 255.0) as u8
    }
}
