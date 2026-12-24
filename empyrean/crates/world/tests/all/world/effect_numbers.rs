//! Divergence: V497
//! A world's scripts and sounds go out as its own files number them, told from the files' human
//! tables: the later files moved the scripts in May 2006 and the sounds in July 2012, so a month
//! between the two has one of each. A spell table names its effects in the same numbers.

use dereth_assets::audio::{SoundTable, SoundTableNode};
use dereth_assets::effect_numbering::{HUMAN_SCRIPT_TABLE, HUMAN_SOUND_TABLE};
use dereth_primitives::DataId;
use empyrean_dat::{DatDatabaseType::Portal, FakeDats};
use empyrean_entity::enums::{PlayScript, Sound};
use empyrean_entity::ObjectGuid;
use empyrean_net::{SessionId, SessionState};
use empyrean_world::network::game_messages::game_message::{
    enqueue_send, start_capture, take_sent,
};
use empyrean_world::network::game_messages::messages::game_message_script::game_message_script;
use empyrean_world::network::game_messages::messages::game_message_sound::game_message_sound;
use empyrean_world::sessions::SessionData;
use empyrean_world::World;

use crate::support::clock_and_object_lifetime::world;

const SPELL_TABLE: u32 = 0x0E00_000E;

/// A world whose files' human tables have these rows, and whose first spell plays `effect`.
fn on_files(scripts: &[u32], sound: u32, effect: u32) -> (World, u32) {
    let mut table = vec![HUMAN_SCRIPT_TABLE.0, u32::try_from(scripts.len()).unwrap()];
    table.extend(scripts.iter().flat_map(|&row| [row, 0]));
    let sounds = SoundTable {
        id: HUMAN_SOUND_TABLE,
        nodes: vec![SoundTableNode {
            key: sound,
            data: Vec::new(),
            children: Vec::new(),
        }],
    };
    let mut spells = empyrean_dat::fake::sample::spell_table();
    spells.id = DataId(SPELL_TABLE);
    let first = *spells.spells.keys().next().expect("a spell");
    spells.spells.get_mut(&first).unwrap().caster_effect = effect;
    let raw = |words: Vec<u32>| words.into_iter().flat_map(u32::to_le_bytes).collect();
    let mut w = world();
    w.dats = FakeDats::new()
        .with_raw(Portal, HUMAN_SCRIPT_TABLE.0, raw(table))
        .with_raw(Portal, HUMAN_SOUND_TABLE.0, sounds.encode())
        .with_raw(Portal, SPELL_TABLE, spells.encode())
        .build()
        .unwrap();
    let effect = w.dats.portal_dat().spell_table().spells[&first].caster_effect;
    (w, effect)
}

/// The numbers the unhide script and the pick-up sound go out as.
fn sent(w: &mut World) -> [u32; 2] {
    let session = SessionId {
        client_id: 1,
        generation: 1,
    };
    w.sessions.insert(
        session,
        SessionData {
            state: SessionState::WorldConnected,
            ..Default::default()
        },
    );
    let guid = ObjectGuid::new(0x5000_0001);
    start_capture();
    enqueue_send(
        w,
        session,
        game_message_script(guid, PlayScript::UnHide, 1.0),
    );
    enqueue_send(w, session, game_message_sound(guid, Sound::PickUpItem, 1.0));
    let sent = take_sent();
    [0, 1].map(|i| u32::from_le_bytes(sent[i].2[8..12].try_into().unwrap()))
}

#[test]
fn a_world_speaks_the_numbers_its_own_later_files_hold() {
    let (unhide, pick_up) = (PlayScript::UnHide.0, Sound::PickUpItem.0);
    // July 2005 to April 2006: scripts and sounds both as the older files have them.
    let (mut w, effect) = on_files(&[0x74, 0x75], 0x76, 0x72);
    assert_eq!(sent(&mut w), [unhide - 1, pick_up - 0x15]);
    assert_eq!(effect, 0x73, "the server works in the later numbers");
    // May 2006 to June 2012: only the sounds.
    let (mut w, effect) = on_files(&[0x75, 0x76], 0x76, 0x73);
    assert_eq!(sent(&mut w), [unhide, pick_up - 0x15]);
    assert_eq!(effect, 0x73);
    // From July 2012: neither.
    let (mut w, effect) = on_files(&[0x75, 0x76], 0x8B, 0x73);
    assert_eq!(sent(&mut w), [unhide, pick_up]);
    assert_eq!(effect, 0x73);
}
