//! A creature's sounds: the waves AC2 plays at moments of its clips (an attack's swing and cry, a
//! wound, a death, a step), as Asheron's Call's own waves and a sound table, and where in each
//! clip the table's sounds play.
//!
//! AC2 plays a clip's sounds through the effects it fires: each is looked up in the body's
//! effect table and the tables that table extends, and each entry listed for it that has sounds
//! plays one of them at random. Here each such entry, at each chance a clip fires it with, is a
//! sound type of the table, its sounds the type's rows, and the clip's animation plays the type
//! through a sound-table hook at the same moment. The entry the body's first wound clip (a twitch
//! or a stagger) fires is also the table's three wounds, which the server plays on a hard blow.
//! An entry's music settings (DirectMusic segments, which a few bodies' idle cries are) are left
//! out: only its plain sounds are taken.

use std::collections::BTreeMap;

use auberean_assets::entity::Entity;
use auberean_assets::fx::{FxData, FxNode, FxTable};
use auberean_assets::sound::{SoundInfo, Wave as Ac2Wave};
use auberean_assets::visual::{PartGroup, VisualDesc};
use dereth_ac2_convert::records::Records;
use dereth_assets::audio::{SoundEntry, SoundTableNode};
use dereth_assets::{SoundTable, Wave};
use dereth_primitives::DataId;

use super::make::Ids;
use super::table::Table;
use crate::ac2_look::creature::keyframes;
use crate::ac2_look::source::Ac2;

/// Asheron's Call's sound types (a sound table's keys) a creature's sounds take.
pub mod kind {
    /// Attack 1 to 3, then special attack 1 to 3.
    pub const ATTACK: [u32; 6] = [0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
    /// Damage 1 to 3: the wound clips' other sounds.
    pub const DAMAGE: [u32; 3] = [0x09, 0x0A, 0x0B];
    /// Wound 1 to 3: what the server plays on the creature when a blow takes a quarter of its
    /// health or more.
    pub const WOUND: [u32; 3] = [0x0C, 0x0D, 0x0E];
    /// Death 1 to 3.
    pub const DEATH: [u32; 3] = [0x0F, 0x10, 0x11];
    /// Grunt 1 to 3: the sounds of standing and falling.
    pub const GRUNT: [u32; 3] = [0x12, 0x13, 0x14];
    /// Footstep 1 and 2, and walk.
    pub const STEP: [u32; 3] = [0x37, 0x38, 0x39];
    /// The fifty numbered trigger types, for the sounds a kind has no type left for.
    pub const TRIGGER: std::ops::RangeInclusive<u32> = 0x98..=0xC9;
}

/// The AC2 wave format a sound must be in: PCM, which Asheron's Call's waves hold as they are.
const PCM: u16 = 1;

/// The top byte of an AC2 plain sound setting's id (`.sif`); a music setting's (`.mif`) is `0x2C`.
const SOUND_SETTING: u32 = 0x2A;

/// What a motion's sounds are: a swing, a wound, a death, a step or anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Attack,
    Wound,
    Death,
    Step,
    Other,
}

fn kind_of(command: &str) -> Kind {
    match command {
        "Dead" => Kind::Death,
        c if c.starts_with("Attack") => Kind::Attack,
        c if c.starts_with("Twitch") || c.starts_with("Stagger") => Kind::Wound,
        c if c.starts_with("Walk")
            || c.starts_with("Run")
            || c.starts_with("SideStep")
            || c.starts_with("Turn") =>
        {
            Kind::Step
        }
        _ => Kind::Other,
    }
}

/// A family's sounds made: its sound table (none when its clips play no sound), the sound types
/// each clip plays and the share of the clip each plays at, and each type's waves and the AC2
/// effect it is made from.
#[derive(Debug, Clone, Default)]
pub struct Sounds {
    pub table: Option<DataId>,
    pub cues: BTreeMap<u32, Vec<(f64, u32)>>,
    pub types: BTreeMap<u32, (u32, Vec<DataId>)>,
}

impl Sounds {
    /// The sound types clip `clip` plays, and the share of the clip each plays at.
    #[must_use]
    pub fn cues(&self, clip: u32) -> &[(f64, u32)] {
        self.cues.get(&clip).map_or(&[], Vec::as_slice)
    }
}

/// The body's effect table: the entries its whole-object group lists itself, and the stored
/// table it names (searched with the tables it extends). The nearest description up the body's
/// chain that has either gives them.
struct Effects {
    own: Vec<(u32, Vec<FxData>)>,
    stored: Option<u32>,
}

/// Effect tables extending others this deep are not followed farther.
const MOST_TABLES: usize = 16;

impl Effects {
    fn of(ac2: &Ac2, entity: u32) -> Result<Self, String> {
        let e: Entity = ac2
            .record(entity)
            .ok_or_else(|| format!("entity {entity:08X} will not read"))?;
        let mut at = e.object;
        for _ in 0..MOST_TABLES {
            let Some(id) = at else { break };
            let vd: VisualDesc = ac2
                .record(id)
                .ok_or_else(|| format!("description {id:08X} will not read"))?;
            if let Some(PartGroup {
                fx_table,
                fx_overrides,
                ..
            }) = vd.global
            {
                if fx_table.is_some() || fx_overrides.is_some() {
                    return Ok(Self {
                        own: fx_overrides.unwrap_or_default(),
                        stored: fx_table.map(|t| t.0),
                    });
                }
            }
            at = vd.parent.map(|p| p.0);
        }
        Ok(Self {
            own: Vec::new(),
            stored: None,
        })
    }

    /// Every entry listed for `effect`: the group's own list, else every list the stored table
    /// and the tables it extends hold for it, in order and depth first.
    fn entries(&self, ac2: &Ac2, effect: u32) -> Vec<FxData> {
        if let Some((_, list)) = self.own.iter().find(|(e, _)| *e == effect) {
            return list.clone();
        }
        let mut out = Vec::new();
        if let Some(t) = self.stored {
            collect(ac2, t, effect, 0, &mut out);
        }
        out
    }
}

fn collect(ac2: &Ac2, table: u32, effect: u32, depth: usize, out: &mut Vec<FxData>) {
    if depth > MOST_TABLES {
        return;
    }
    let Some(t) = ac2.record::<FxTable>(table) else {
        return;
    };
    if let Some((_, list)) = t.effects.iter().find(|(e, _)| *e == effect) {
        out.extend(list.iter().cloned());
    }
    for sub in &t.sub_tables {
        collect(ac2, sub.0, effect, depth + 1, out);
    }
}

/// The plain sound settings an entry plays: its own, else (a step's, made only for the ground's
/// kinds) the first ground's that has any.
fn entry_sounds(d: &FxData) -> Option<Vec<u32>> {
    fn plain(n: &FxNode) -> Option<Vec<u32>> {
        let s: Vec<u32> = n
            .sounds
            .iter()
            .flatten()
            .map(|s| s.0)
            .filter(|&s| s >> 24 == SOUND_SETTING)
            .collect();
        (!s.is_empty()).then_some(s)
    }
    plain(&d.default).or_else(|| d.by_terrain.iter().find_map(|(_, n)| plain(n)))
}

/// One moment a clip plays an entry's sounds.
struct Cue {
    clip: u32,
    share: f64,
    entry: usize,
    chance: f32,
    kind: Kind,
}

/// The family's sounds as Asheron's Call's records, added to `out` with ids from `ids`.
///
/// # Errors
/// A clip or an entity that does not read, or a sound whose wave is not PCM.
pub fn make(ac2: &Ac2, t: &Table, ids: &mut Ids, out: &mut Records) -> Result<Sounds, String> {
    let effects = Effects::of(ac2, t.entity)?;
    // Each entry with sounds, by its effect and its place in the effect's list, in order of first
    // use; its AC2 sound settings.
    let mut entries: Vec<((u32, usize), Vec<u32>)> = Vec::new();
    let mut cues: Vec<Cue> = Vec::new();
    for m in &t.motion {
        let clip = keyframes(ac2, m.animation)?;
        let period = f64::from(clip.period).max(1e-6);
        for trigger in clip.events.iter().flat_map(|e| e.effects.iter()) {
            if trigger.stop {
                continue;
            }
            // A moment is kept as a share of the clip where it is no more than one, else in
            // seconds.
            let time = f64::from(trigger.time);
            let share = if time <= 1.0 { time } else { time / period }.clamp(0.0, 1.0);
            for (i, d) in effects.entries(ac2, trigger.effect).iter().enumerate() {
                let Some(sounds) = entry_sounds(d) else {
                    continue;
                };
                let key = (trigger.effect, i);
                let entry = entries
                    .iter()
                    .position(|(k, _)| *k == key)
                    .unwrap_or_else(|| {
                        entries.push((key, sounds));
                        entries.len() - 1
                    });
                let same = |c: &Cue| {
                    c.clip == m.animation
                        && c.entry == entry
                        && c.share.to_bits() == share.to_bits()
                        && c.chance.to_bits() == trigger.probability.to_bits()
                };
                if !cues.iter().any(same) {
                    cues.push(Cue {
                        clip: m.animation,
                        share,
                        entry,
                        chance: trigger.probability,
                        kind: kind_of(&m.command),
                    });
                }
            }
        }
    }
    if entries.is_empty() {
        return Ok(Sounds::default());
    }

    // Each AC2 wave once, as an Asheron's Call wave, in order of first use.
    let mut waves: BTreeMap<u32, DataId> = BTreeMap::new();
    let mut rows_of: Vec<Vec<(DataId, f32)>> = Vec::new();
    for (_, settings) in &entries {
        let mut rows = Vec::new();
        for &s in settings {
            let info: SoundInfo = ac2
                .record(s)
                .ok_or_else(|| format!("sound {s:08X} will not read"))?;
            let id = match waves.get(&info.sound) {
                Some(id) => *id,
                None => {
                    let w: Ac2Wave = ac2
                        .record(info.sound)
                        .ok_or_else(|| format!("wave {:08X} will not read", info.sound))?;
                    if w.tag() != PCM {
                        return Err(format!(
                            "wave {:08X} is in format {}, not PCM",
                            info.sound,
                            w.tag()
                        ));
                    }
                    let id = ids.next(0x0A);
                    out.add(id, wave(id, &w));
                    waves.insert(info.sound, id);
                    id
                }
            };
            rows.push((id, info.priority));
        }
        rows_of.push(rows);
    }

    // A sound type for each entry at each chance it is played with: the wound entry, sure to
    // play, is wound 1 (and 2 and 3); every other by the kind of the clip that first plays it.
    let wound = cues.iter().find(|c| c.kind == Kind::Wound).map(|c| c.entry);
    let mut free: BTreeMap<Kind, Vec<u32>> = BTreeMap::from([
        (Kind::Attack, kind::ATTACK.to_vec()),
        (Kind::Wound, kind::DAMAGE.to_vec()),
        (Kind::Death, kind::DEATH.to_vec()),
        (Kind::Step, kind::STEP.to_vec()),
        (Kind::Other, kind::GRUNT.to_vec()),
    ]);
    let mut spare = kind::TRIGGER;
    let mut types: BTreeMap<u32, (u32, Vec<DataId>)> = BTreeMap::new();
    let mut rows: BTreeMap<u32, (usize, f32)> = BTreeMap::new();
    let mut type_of: BTreeMap<(usize, u32), u32> = BTreeMap::new();
    if let Some(w) = wound {
        for k in kind::WOUND {
            rows.insert(k, (w, 1.0));
        }
        type_of.insert((w, 1.0f32.to_bits()), kind::WOUND[0]);
    }
    let mut made: BTreeMap<u32, Vec<(f64, u32)>> = BTreeMap::new();
    for c in &cues {
        let key = (c.entry, c.chance.to_bits());
        let k = match type_of.get(&key) {
            Some(k) => *k,
            None => {
                let first = cues
                    .iter()
                    .find(|o| o.entry == c.entry)
                    .map_or(c.kind, |o| o.kind);
                let slots = free.get_mut(&first).filter(|s| !s.is_empty());
                let k = match slots {
                    Some(s) => s.remove(0),
                    None => spare
                        .next()
                        .ok_or("more sounds than a sound table has types for")?,
                };
                type_of.insert(key, k);
                rows.insert(k, (c.entry, c.chance));
                k
            }
        };
        made.entry(c.clip).or_default().push((c.share, k));
    }

    let table_id = ids.next(0x20);
    let mut nodes = vec![SoundTableNode {
        key: 0,
        data: vec![SoundEntry {
            sound_id: DataId(0),
            priority: 0.0,
            probability: 1.0,
            volume: 1.0,
        }],
        children: Vec::new(),
    }];
    for (&k, &(entry, chance)) in &rows {
        let mut data: Vec<SoundEntry> = rows_of[entry]
            .iter()
            .map(|&(sound_id, priority)| SoundEntry {
                sound_id,
                priority,
                probability: chance,
                volume: 1.0,
            })
            .collect();
        // The client picks one of a list's rows by a draw that never reaches its last, so a list
        // of several ends in its first again.
        if data.len() > 1 {
            data.push(data[0]);
        }
        let entry_effect = entries[entry].0 .0;
        types.insert(
            k,
            (entry_effect, rows_of[entry].iter().map(|r| r.0).collect()),
        );
        let child = u32::try_from(nodes.len()).unwrap_or(0);
        nodes[0].children.push(child);
        nodes.push(SoundTableNode {
            key: k,
            data,
            children: Vec::new(),
        });
    }
    out.add(
        table_id,
        SoundTable {
            id: table_id,
            nodes,
        }
        .encode(),
    );
    Ok(Sounds {
        table: Some(table_id),
        cues: made,
        types,
    })
}

/// AC2's wave `w` as Asheron's Call's wave record `id`: the same format block and samples.
fn wave(id: DataId, w: &Ac2Wave) -> Vec<u8> {
    Wave {
        id,
        header_size: u32::try_from(w.format.len()).unwrap_or(0),
        data_size: u32::try_from(w.data.len()).unwrap_or(0),
        header: w.format.clone(),
        data_offset: 0,
        format: None,
    }
    .encode(&w.data)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the AC2 creatures' sounds)
    use super::*;

    /// A motion's name says what its sounds are: an attack's, a twitch's or a stagger's (a
    /// wound's), a death's, a step's or a turn's, else another's.
    #[test]
    fn a_motions_name_says_what_its_sounds_are() {
        assert_eq!(kind_of("AttackHigh1"), Kind::Attack);
        assert_eq!(kind_of("Twitch2"), Kind::Wound);
        assert_eq!(kind_of("StaggerBackward"), Kind::Wound);
        assert_eq!(kind_of("Dead"), Kind::Death);
        assert_eq!(kind_of("WalkForward"), Kind::Step);
        assert_eq!(kind_of("TurnRight"), Kind::Step);
        assert_eq!(kind_of("Ready"), Kind::Other);
        assert_eq!(kind_of("Falling"), Kind::Other);
    }

    /// Every sound type a creature's sounds take is a different one.
    #[test]
    fn the_sound_types_are_all_different() {
        let mut all: Vec<u32> = kind::ATTACK
            .iter()
            .chain(&kind::DAMAGE)
            .chain(&kind::WOUND)
            .chain(&kind::DEATH)
            .chain(&kind::GRUNT)
            .chain(&kind::STEP)
            .copied()
            .chain(kind::TRIGGER)
            .collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
    }
}
