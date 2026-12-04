//! What the scene draws only for a world converted from Asheron's Call 2, so that its content looks
//! as it was made to: its dungeons in their own light ([`lighting`]), its rooms lit as their own
//! lights bake them ([`room_light`]), its walls and floors under their own detail pictures
//! ([`detail`]) and its sky in its own colors by the hour (read here, drawn by [`crate::sky`]).
//! The remaster is handed the same records for its own drawing (`remaster_ac2_content`).
//!
//! Each piece acts only where the world's own records ([`dereth_assets::ac2_content`]) name what it
//! changes: a dungeon's cells, a surface, the sky. The game's own content never reaches it, and a
//! world without the records, as every retail world is, is drawn exactly as the game draws it.
//! These are not differences from the game to correct: they are what a converted world needs on
//! top of it. Each place the game's drawing meets them is a single call into this module.

use std::sync::Arc;

use dereth_assets::ac2_content::dungeon_light::{DungeonLight, DungeonLook};
use dereth_assets::ac2_content::room_light::{RoomLight, RoomLights};
use dereth_assets::ac2_content::sky_tints::SkyTints;
use dereth_assets::ac2_content::surface_detail::SurfaceDetail;
use dereth_dat::RetailDatStore;
use dereth_primitives::DataId;

#[path = "detail.rs"]
pub(super) mod detail;
#[path = "lighting.rs"]
pub(super) mod lighting;
#[path = "room_light.rs"]
pub(super) mod room_light;

/// A converted world's records, read once when its scene is made; every one `None` for a world
/// without them.
#[derive(Debug, Default)]
pub(crate) struct Ac2Content {
    /// Its dungeons' own light.
    pub(crate) dungeon_light: Option<DungeonLight>,
    /// Its surfaces' own detail pictures, shared with the bake workers.
    pub(crate) surface_detail: Option<Arc<SurfaceDetail>>,
    /// Its sky's colors by the hour.
    pub(crate) sky_tints: Option<SkyTints>,
    /// Its rooms' own light, shared with the bake workers: its one record of every room, or its
    /// records by block, each read with its block.
    pub(crate) room_light: Option<Arc<RoomLights>>,
}

impl Ac2Content {
    /// The records the world `store` holds carries in its overlay. A record that does not read
    /// is left out, with a warning, and what it would change is drawn as the game draws it.
    pub(crate) fn load(store: &RetailDatStore) -> Self {
        use dereth_assets::ac2_content::{DUNGEON_LIGHT, SKY_TINTS, SURFACE_DETAIL};
        Self {
            dungeon_light: read(store, DUNGEON_LIGHT, "dungeon light", DungeonLight::decode),
            surface_detail: read(
                store,
                SURFACE_DETAIL,
                "surface detail",
                SurfaceDetail::decode,
            )
            .map(Arc::new),
            sky_tints: read(store, SKY_TINTS, "sky tints", SkyTints::decode),
            room_light: room_lights(store).map(Arc::new),
        }
    }

    /// The dungeon whose cells hold `cell`, when the world's dungeon light names one; never an
    /// outdoor cell.
    pub(crate) fn dungeon_at(&self, cell: u32) -> Option<&DungeonLook> {
        if cell & 0xFFFF < 0x100 {
            return None;
        }
        self.dungeon_light.as_ref()?.at(cell)
    }
}

/// The world's rooms' own light: the one record of every room a world made before the records by
/// block carries, when `store` holds it, or else the records by block, when it holds any.
fn room_lights(store: &RetailDatStore) -> Option<RoomLights> {
    use dereth_assets::ac2_content::room_light::{light_block, ROOM_LIGHT};
    if let Ok(bytes) = store.read_portal(ROOM_LIGHT) {
        return match RoomLight::decode(&bytes) {
            Ok(r) => Some(RoomLights::whole(r)),
            Err(e) => {
                tracing::warn!("the world's room light does not read, and is left out: {e}");
                None
            }
        };
    }
    if !store
        .ids_of(dereth_dat::DbType::RenderMesh)
        .into_iter()
        .any(|id| light_block(id).is_some())
    {
        return None;
    }
    let store = store.clone();
    Some(RoomLights::by_block(Box::new(move |id| {
        store.read_portal(id).ok()
    })))
}

/// The record `id` of the world `store` holds, when its overlay carries it and it reads.
fn read<T, E: std::fmt::Display>(
    store: &RetailDatStore,
    id: DataId,
    what: &str,
    decode: impl FnOnce(&[u8]) -> Result<T, E>,
) -> Option<T> {
    let bytes = store.read_portal(id).ok()?;
    match decode(&bytes) {
        Ok(r) => Some(r),
        Err(e) => {
            tracing::warn!("the world's {what} does not read, and is left out: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_assets::ac2_content::room_light::{RoomCell, ROOM_LIGHT};

    /// The retail files with an overlay holding `records`, in `scratch`'s folder `name`.
    fn world(
        scratch: &dereth_dat::testing::ScratchDir,
        name: &str,
        records: &[(DataId, Vec<u8>)],
    ) -> RetailDatStore {
        use dereth_dat::overlay::{OverlayDir, OverlayWriter};
        let dir = OverlayDir::new(&scratch.path().join(name)).expect("an overlay folder");
        let plain = dereth_dat::testing::open_store_or_fail();
        let portal = plain.portal().base();
        let revision = dereth_dat::decompose::revision_over(&portal);
        let mut w = OverlayWriter::open_or_create(
            &dir.container(dereth_dat::ModernDat::Portal),
            &portal,
            "client_portal.dat",
            "a-converted-world",
            1,
        )
        .expect("the portal overlay");
        for (id, bytes) in records {
            w.save(&portal, *id, bytes, 1, revision, 1)
                .expect("the record saved");
        }
        w.add_iteration(revision, 1).expect("the revision");
        w.flush(1).expect("flushed");
        drop(w);
        plain.with_overlay(&dir, None).expect("the overlay laid")
    }

    /// Behaviour: rendering.lighting.a-worlds-room-light-is-read-with-each-block
    /// A world's rooms take the same light from its records by block as from the one record of
    /// every room an older world carries, which is read whole wherever it is held; a world with
    /// neither has no room light.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_world_is_lit_alike_by_its_records_by_block_and_by_its_one_record() {
        let cells: Vec<RoomCell> = [0x019E_0100u32, 0x019E_0101, 0xFEF1_0270, 0xFEF1_0271]
            .iter()
            .enumerate()
            .map(|(i, &cell)| RoomCell {
                cell,
                colors: if i == 1 {
                    vec![[0, 0, 0]; 4]
                } else {
                    (0..9u8).map(|v| [v, 40 + v, 200 - v]).collect()
                },
            })
            .collect();
        let one = (ROOM_LIGHT, RoomLight::encode(&cells));
        let blocks = RoomLight::encode_blocks(&cells);
        let scratch = dereth_dat::testing::ScratchDir::new("room-light-by-block").expect("scratch");
        let older = room_lights(&world(&scratch, "older", std::slice::from_ref(&one)))
            .expect("the older world's room light");
        let by_block = room_lights(&world(&scratch, "by-block", &blocks))
            .expect("the world's room light by block");
        let mut both_records = blocks.clone();
        both_records.push(one);
        let both = room_lights(&world(&scratch, "both", &both_records)).expect("both");
        assert!(room_lights(&world(&scratch, "none", &[])).is_none());
        // The one record is read whole, with the world; the records by block only with a block.
        assert!(older.held_bytes() > 0 && both.held_bytes() == older.held_bytes());
        assert_eq!(by_block.held_bytes(), 0);
        for cell in [
            0x019E_0100,
            0x019E_0101,
            0x019E_0102,
            0xFEF1_0270,
            0xFEF1_0271,
            0x0123_0100,
        ] {
            assert_eq!(older.of(cell), by_block.of(cell), "{cell:#010X}");
            assert_eq!(older.of(cell), both.of(cell), "{cell:#010X}");
            assert_eq!(older.names(cell), by_block.names(cell), "{cell:#010X}");
        }
        assert!(by_block.of(0xFEF1_0270).is_some());
        assert!(by_block.held_bytes() > 0);
    }
}
