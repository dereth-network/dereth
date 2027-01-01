//! Sounds and effects that come with what is borrowed.

use dereth_assets::audio::{SoundEntry, SoundTable, SoundTableNode, Wave};
use dereth_assets::motion::{PhysicsScript, PhysicsScriptTable, ScriptAndMod, ScriptStep};
use dereth_assets::world::ParticleEmitterInfo;
use dereth_assets::{AnimHook, HookData};
use dereth_primitives::records::{HookCallPes, HookCreateParticle};
use dereth_primitives::{Frame, Quat, Vec3};

use super::*;

const WAVE: DataId = DataId(0x0A00_0001);
const SOUNDS: DataId = DataId(0x2000_0009);
const EMITTER: DataId = DataId(0x3200_0001);
const SCRIPT: DataId = DataId(0x3300_0001);
const CALLED: DataId = DataId(0x3300_0002);
const SCRIPTS: DataId = DataId(0x3400_0009);
/// The tables that tell how a month numbers sounds and scripts.
const TELLS: (DataId, DataId) = (DataId(0x2000_0001), DataId(0x3400_0004));

/// A sound table that plays [`WAVE`] for each of `sounds`.
fn sounds(id: DataId, sounds: &[u32]) -> Vec<u8> {
    let row = |key: u32| SoundTableNode {
        key,
        data: vec![SoundEntry {
            sound_id: WAVE,
            priority: 0.0,
            probability: 1.0,
            volume: 1.0,
        }],
        children: Vec::new(),
    };
    let root = SoundTableNode {
        key: 0,
        data: Vec::new(),
        children: (1..).take(sounds.len()).collect(),
    };
    let nodes = [root].into_iter().chain(sounds.iter().map(|n| row(*n)));
    let nodes = nodes.collect();
    SoundTable { id, nodes }.encode()
}

/// A script table that runs [`SCRIPT`] for each of `effects`.
fn scripts(id: DataId, effects: &[u32]) -> Vec<u8> {
    let row = ScriptAndMod {
        modifier: 1.0,
        script_id: SCRIPT,
    };
    let script_table = effects.iter().map(|n| (*n, vec![row])).collect();
    PhysicsScriptTable { id, script_table }.encode()
}

fn script(id: DataId, steps: Vec<HookData>) -> Vec<u8> {
    let hook_type = |data: &HookData| match data {
        HookData::Sound { .. } => 1,
        HookData::SoundTable { .. } => 2,
        HookData::CreateParticle(_) => 13,
        HookData::CallPes(_) => 19,
        other => panic!("{other:?}"),
    };
    let step = |data: HookData| ScriptStep {
        start_time: 0.5,
        hook: AnimHook {
            hook_type: hook_type(&data),
            direction: 1,
            data,
        },
    };
    let script_data = steps.into_iter().map(step).collect();
    PhysicsScript { id, script_data }.encode()
}

fn wave(sample: u8) -> Vec<u8> {
    let w = Wave {
        id: WAVE,
        header_size: 18,
        data_size: 4,
        header: vec![1; 18],
        data_offset: 0,
        format: None,
    };
    w.encode(&[sample; 4])
}

/// A month whose tables tell its numbering by `tells`, a sound and a script, with a body that runs
/// [`SCRIPT`], and tables of `rows`: sounds and scripts.
fn month(era: EraId, tells: (u32, u32), rows: (&[u32], &[u32])) -> Files {
    let mut out = bare(era);
    let mut body = out.see::<Setup>(BODY);
    body.default_script_id = SCRIPT;
    // All zeros but for what it is: an emitter of no model.
    let mut emitter = vec![0; 176];
    emitter[..4].copy_from_slice(&EMITTER.raw().to_le_bytes());
    let puff = HookCreateParticle {
        emitter_info_id: EMITTER,
        part_index: 0,
        offset: Frame::new(Vec3::ZERO, Quat::IDENTITY),
        emitter_id: 1,
    };
    let call = HookCallPes {
        pes: CALLED,
        pause: 0.0,
    };
    let steps = vec![
        HookData::CreateParticle(puff),
        HookData::CallPes(call),
        HookData::SoundTable {
            sound_type: rows.0.last().copied().unwrap_or(1),
        },
    ];
    out.held.extend([
        (BODY, body.encode_for(era).unwrap()),
        (TELLS.0, sounds(TELLS.0, &[tells.0])),
        (TELLS.1, scripts(TELLS.1, &[tells.1])),
        (WAVE, wave(7)),
        (SOUNDS, sounds(SOUNDS, rows.0)),
        (EMITTER, emitter),
        (SCRIPT, script(SCRIPT, steps)),
        (
            CALLED,
            script(CALLED, vec![HookData::Sound { sound_id: WAVE }]),
        ),
        (SCRIPTS, scripts(SCRIPTS, rows.1)),
    ]);
    out
}

/// What tells the last months' numbering, and the first ones'.
const LATER: (u32, u32) = (0x8B, 118);
const EARLIER: (u32, u32) = (0x76, 117);

const ROW: &str = "[[borrowed]]\nname = \"guard\"\nfrom = \"another\"\n\
                   records = [0x02000009, 0x20000009, 0x34000009]\n";

/// The sounds and the effects the guard has in `to`, and the sound its script plays.
fn numbers(own: &Own, to: &Files) -> (Vec<u32>, Vec<u32>, Option<u32>) {
    let table = to.see::<SoundTable>(id(own, Kind::SoundTable, "looks:guard"));
    let rows = table.nodes[0].children.iter();
    let sounds = rows.map(|n| table.nodes[*n as usize].key).collect();
    let table = to.see::<PhysicsScriptTable>(id(own, Kind::ScriptTable, "looks:guard"));
    let effects = table.script_table.keys().copied().collect();
    let body = to.see::<Setup>(id(own, Kind::Setup, "looks:guard"));
    let script = to.see::<PhysicsScript>(body.default_script_id);
    let played = script.script_data.iter().find_map(|s| match s.hook.data {
        HookData::SoundTable { sound_type } => Some(sound_type),
        _ => None,
    });
    (sounds, effects, played)
}

#[test]
fn a_sound_and_an_effect_come_with_all_they_need() {
    let from = month(EraId::Eor, LATER, (&[1], &[4]));
    let own = pinned(ROW, &from);
    let (to, left) = brought(&own, &from, bare(EraId::Infiltration));
    assert!(left.is_empty(), "{left:?}");

    let table = to.see::<SoundTable>(id(&own, Kind::SoundTable, "looks:guard"));
    let heard = table.nodes[1].data[0].sound_id;
    assert_eq!(heard, id(&own, Kind::Wave, "looks:guard-0a000001"));
    let w = to.see::<Wave>(heard);
    assert_eq!(w.payload(&to.held[&heard]), Some(&[7; 4][..]));

    let table = to.see::<PhysicsScriptTable>(id(&own, Kind::ScriptTable, "looks:guard"));
    let run = table.script_table[&4][0].script_id;
    let body = to.see::<Setup>(id(&own, Kind::Setup, "looks:guard"));
    assert_eq!(body.default_script_id, run);
    let steps = to.see::<PhysicsScript>(run).script_data;
    let HookData::CreateParticle(puff) = &steps[0].hook.data else {
        panic!("{steps:?}")
    };
    to.see::<ParticleEmitterInfo>(puff.emitter_info_id);
    assert_eq!(
        puff.emitter_info_id,
        id(&own, Kind::Emitter, "looks:guard-32000001")
    );
    let HookData::CallPes(call) = &steps[1].hook.data else {
        panic!("{steps:?}")
    };
    let called = to.see::<PhysicsScript>(call.pes).script_data;
    assert_eq!(called[0].hook.data, HookData::Sound { sound_id: heard });
}

#[test]
fn a_sound_the_month_has_the_same_is_used_and_another_of_its_number_is_not() {
    let from = month(EraId::Eor, LATER, (&[1], &[4]));
    let own = pinned(ROW, &from);
    let new = id(&own, Kind::Wave, "looks:guard-0a000001");
    for (sample, used) in [(7, WAVE), (8, new)] {
        let mut month = bare(EraId::Infiltration);
        month.held.insert(WAVE, wave(sample));
        let (to, _) = brought(&own, &from, month);
        let table = to.see::<SoundTable>(id(&own, Kind::SoundTable, "looks:guard"));
        assert_eq!(table.nodes[1].data[0].sound_id, used);
        assert_eq!(to.held.contains_key(&new), used == new);
    }
}

#[test]
fn sounds_and_effects_get_the_numbers_of_an_older_month_or_are_left_out_and_said() {
    let from = month(
        EraId::Eor,
        LATER,
        (&[0x75, 0x80, 0x8F, 0xCA], &[29, 30, 31]),
    );
    let own = pinned(ROW, &from);
    let june = month(EraId::Infiltration, EARLIER, (&[1], &[4]));
    let (to, left) = brought(&own, &from, june);
    assert_eq!(
        numbers(&own, &to),
        (vec![0x75, 0x7A, 0xB5], vec![29, 30], Some(0xB5))
    );
    let what: Vec<_> = left.iter().map(|l| (l.record, l.what)).collect();
    assert_eq!(
        what,
        [(SOUNDS, What::Sound(0x80)), (SCRIPTS, What::Script(30))]
    );
}

#[test]
fn sounds_and_effects_get_the_numbers_of_a_later_month() {
    let from = month(EraId::Infiltration, EARLIER, (&[0x75, 0x7A], &[29, 30]));
    let own = pinned(ROW, &from);
    let (to, left) = brought(&own, &from, month(EraId::Eor, LATER, (&[1], &[4])));
    assert_eq!(
        numbers(&own, &to),
        (vec![0x75, 0x8F], vec![29, 31], Some(0x8F))
    );
    assert!(left.is_empty(), "{left:?}");

    // Between the two changes, the scripts had moved and the sounds had not.
    let between = month(EraId::Eor, (0x76, 118), (&[1], &[4]));
    let (to, _) = brought(&own, &from, between);
    assert_eq!(
        numbers(&own, &to),
        (vec![0x75, 0x7A], vec![29, 31], Some(0x7A))
    );
}

#[test]
fn what_is_numbered_otherwise_is_not_the_same_for_having_the_same_bytes() {
    // The script of both months plays the sound 0x7A: another one in each.
    let from = month(EraId::Eor, LATER, (&[0x7A], &[4]));
    let own = pinned(ROW, &from);
    let between = month(EraId::Eor, (0x76, 118), (&[0x7A], &[4]));
    let (to, left) = brought(&own, &from, between);
    let body = to.see::<Setup>(id(&own, Kind::Setup, "looks:guard"));
    assert_ne!(body.default_script_id, SCRIPT);
    assert_eq!(numbers(&own, &to), (vec![], vec![4], None));
    let what: Vec<_> = left.iter().map(|l| (l.record, l.what)).collect();
    let sound = What::Sound(0x7A);
    assert_eq!(what, [(SOUNDS, sound), (SCRIPT, sound)]);
}
