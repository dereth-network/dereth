//! Behaviour: none (how the data files number their sounds, over every held file)
//! Fixture: the historical dat captures (`DERETH_TEST_DAT_CAPTURES_DIR`) and the end-of-retail dats.

use dereth_assets::audio::{SoundTable, SoundTableNode};
use dereth_assets::effect_numbering::EffectNumbering;
use dereth_assets::motion::PhysicsScript;
use dereth_assets::{Decode, HookData};
use dereth_dat::{DatFile, DbType};
use dereth_primitives::DataId;

/// The waves of each sound of a table, in the order it lists them.
fn sounds(t: &SoundTable) -> impl Iterator<Item = (u32, Vec<DataId>)> + '_ {
    let waves = |n: &SoundTableNode| n.data.iter().map(|e| e.sound_id).collect();
    t.nodes.iter().skip(1).map(move |n| (n.key, waves(n)))
}

/// The sounds `script` plays by their numbers.
fn played(script: &PhysicsScript) -> Vec<u32> {
    let steps = script.script_data.iter();
    steps
        .filter_map(|s| match s.hook.data {
            HookData::SoundTable { sound_type } => Some(sound_type),
            _ => None,
        })
        .collect()
}

#[test]
fn every_sound_of_every_held_file_has_the_same_waves_by_its_later_number() {
    let last = dereth_dat::testing::open_store_or_fail();
    let (mut moved, mut voids) = (0, 0);
    for (capture, name, path) in dereth_dat::testing::dat_captures_or_fail() {
        if name != "portal.dat" && name != "client_portal.dat" {
            continue;
        }
        let file = DatFile::open(&path).unwrap();
        let era = file.era();
        let files = EffectNumbering::read(era, |id| file.read(id).ok());
        for id in file.iter_ids().filter(|id| id.raw() >> 24 == 0x20) {
            let Ok(there) = last.read_typed(DbType::STable, id) else {
                continue;
            };
            let there = SoundTable::decode_payload(id, &there).unwrap();
            let here = SoundTable::decode_payload_in(era, id, &file.read(id).unwrap()).unwrap();
            for (n, waves) in sounds(&here) {
                let later = files.sound_from_files(n);
                assert_eq!(
                    files.sound_in_files(later),
                    Some(n),
                    "{capture} {id:?} {n:#X}"
                );
                if later == n {
                    continue;
                }
                let found = sounds(&there).find(|(k, _)| *k == later);
                assert_eq!(found, Some((later, waves)), "{capture} {id:?} {n:#X}");
                moved += 1;
            }
        }
        // The scripts of void magic play three sounds that are in no range of their own.
        for id in (0x3300_128A..=0x3300_1298).map(DataId) {
            let Ok(here) = file.read(id) else { continue };
            let here = PhysicsScript::decode_payload_in(era, id, &here).unwrap();
            let there = last.read_typed(DbType::PhysicsScript, id).unwrap();
            let there = PhysicsScript::decode_payload(id, &there).unwrap();
            for (n, last) in played(&here).into_iter().zip(played(&there)) {
                // They played a sound that hasn't moved until they got their own.
                let later = files.sound_from_files(n);
                if later != n {
                    assert_eq!(later, last, "{capture} {id:?}");
                    voids += 1;
                }
            }
        }
    }
    assert!(
        moved > 1_000 && voids > 0,
        "{moved} rows, {voids} sounds played"
    );
}
