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
use dereth_assets::ac2_content::room_light::RoomLight;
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
    /// Its rooms' own light, shared with the bake workers.
    pub(crate) room_light: Option<Arc<RoomLight>>,
}

impl Ac2Content {
    /// The records the world `store` holds carries in its overlay. A record that does not read
    /// is left out, with a warning, and what it would change is drawn as the game draws it.
    pub(crate) fn load(store: &RetailDatStore) -> Self {
        use dereth_assets::ac2_content::{DUNGEON_LIGHT, ROOM_LIGHT, SKY_TINTS, SURFACE_DETAIL};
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
            room_light: read(store, ROOM_LIGHT, "room light", RoomLight::decode).map(Arc::new),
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
