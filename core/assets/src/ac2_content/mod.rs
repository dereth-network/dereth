//! The records a world built from Asheron's Call 2 carries so that its converted content looks and
//! behaves as it was made to: its sky's colors by the hour, its dungeons' own light, its surfaces'
//! own detail pictures, its rooms' own lights and its particles' own fades.
//!
//! None of them is one of the game's: no retail file holds them, and a world without them, as every
//! retail world is, is drawn and played exactly as the game draws and plays it. Each names what it
//! changes (a dungeon's cells, a surface, a room, an emitter), so nothing outside what it names is
//! touched, and the game's own content never is. They are not differences from the game to
//! correct; they are what a converted world needs on top of the game.
//!
//! Their ids are in the regions' own range (`0x13`), after the region itself, so a world's overlay
//! carries them, a server patches them into clients and a client keeps them as it does the region;
//! a client that does not read one keeps it unread. [`RECORDS`] lists every id given out, so a new
//! record takes the next one (`docs/formats/15-region.md`, "A converted world's records").

use dereth_primitives::DataId;

pub mod dungeon_light;
pub mod particle_curves;
pub mod room_light;
pub mod sky_tints;
pub mod surface_detail;

/// A sky's colors by the hour ([`sky_tints`]).
pub const SKY_TINTS: DataId = DataId(0x1300_0001);
/// Dungeons' own ambient, fog and light ([`dungeon_light`]).
pub const DUNGEON_LIGHT: DataId = DataId(0x1300_0002);
/// Surfaces' own detail pictures ([`surface_detail`]).
pub const SURFACE_DETAIL: DataId = DataId(0x1300_0003);
/// Rooms' own light, each vertex's color as the room's lights leave it ([`room_light`]).
pub const ROOM_LIGHT: DataId = DataId(0x1300_0004);
/// Particles' own size and opacity over their lives ([`particle_curves`]).
pub const PARTICLE_CURVES: DataId = DataId(0x1300_0005);

/// Every record id a converted world's records have been given, with what each holds. A new record
/// takes the next id and is added here.
pub const RECORDS: [(DataId, &str); 5] = [
    (SKY_TINTS, "sky tints"),
    (DUNGEON_LIGHT, "dungeon light"),
    (SURFACE_DETAIL, "surface detail"),
    (ROOM_LIGHT, "room light"),
    (PARTICLE_CURVES, "particle curves"),
];

/// Whether setup `id` is one a converted land made (its props', creatures' or the rest of its
/// bands, [`dereth_dat::bands`]), whose lights are Asheron's Call 2's; a retail setup or a world's
/// own is the game's.
#[must_use]
pub fn is_converted_setup(id: DataId) -> bool {
    dereth_dat::bands::props(0x02).is_some_and(|(first, _)| id.raw() >= first)
}

/// Whether graphics object `id` is one a converted land made (its props', creatures' or the rest
/// of its bands, [`dereth_dat::bands`]), drawn as Asheron's Call 2 drew it; a retail graphics
/// object or a world's own is the game's.
#[must_use]
pub fn is_converted_gfxobj(id: DataId) -> bool {
    dereth_dat::bands::props(0x01).is_some_and(|(first, _)| id.raw() >= first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Behaviour: rendering.converted-content.every-converted-world-record-has-an-id-of-its-own
    /// Every record a converted world carries has its own id, in the regions' range after the
    /// region.
    #[test]
    fn every_converted_world_record_has_an_id_of_its_own() {
        let mut ids: Vec<u32> = RECORDS.iter().map(|(id, _)| id.raw()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(
            ids.len(),
            RECORDS.len(),
            "two records share an id: {RECORDS:?}"
        );
        for (id, what) in RECORDS {
            assert_eq!(id.raw() >> 24, 0x13, "{what} is outside the regions' range");
            assert!(id.raw() > 0x1300_0000, "{what} is the region's own id");
        }
    }

    /// Behaviour: rendering.lighting.a-worlds-room-light-lights-its-own-rooms
    /// A light's setup says whose it is: retail's and a world's own setups are the game's (the
    /// lightning bolt, the purple portal, a world's first and last), a converted land's props,
    /// creatures and the rest of its setups are Asheron's Call 2's (its quick-exit portal).
    #[test]
    fn a_setup_a_converted_land_made_is_told_from_the_games() {
        for game in [
            0x0200_15FD,
            0x0200_01B3,
            0x0200_1C56,
            0x0200_1C57,
            0x0200_5FFF,
        ] {
            assert!(!is_converted_setup(DataId(game)), "{game:#010X}");
        }
        for converted in [
            0x0200_6000,
            0x0200_AFFF,
            0x0200_B000,
            0x0200_BF03,
            0x0200_C000,
            0x0200_FFFF,
        ] {
            assert!(is_converted_setup(DataId(converted)), "{converted:#010X}");
        }
    }

    /// Behaviour: rendering.converted-content.the-remaster-adds-a-worlds-own-glows-to-the-finished-frame
    /// A graphics object says whose it is: retail's and a world's own are the game's (a retail
    /// flame's card, retail's last, a world's first and last), a converted land's props, creatures
    /// and the rest of its graphics objects are Asheron's Call 2's (its flames' cards).
    #[test]
    fn a_graphics_object_a_converted_land_made_is_told_from_the_games() {
        for game in [0x0100_0F7C, 0x0100_4E59, 0x0100_4E5A, 0x0100_7FFF] {
            assert!(!is_converted_gfxobj(DataId(game)), "{game:#010X}");
        }
        for converted in [0x0100_8000, 0x0100_B000, 0x0100_C2C4, 0x0100_FFFF] {
            assert!(is_converted_gfxobj(DataId(converted)), "{converted:#010X}");
        }
    }
}
