//! The numbers of sounds and scripts that what is borrowed names, in the month it comes to.

use std::collections::BTreeSet;

use dereth_assets::audio::SoundTable;
use dereth_assets::effect_numbering::{EffectNumbering, HUMAN_SCRIPT_TABLE, HUMAN_SOUND_TABLE};
use dereth_assets::motion::PhysicsScriptTable;
use dereth_assets::{AnimHook, Decode, HookData};
use dereth_dat::ContainerEra;
use dereth_primitives::DataId;

use super::thing::Thing;
use super::What;

/// The numbering of files of the layout `era`, by the two tables that tell it, each with its own.
pub(super) fn numbering(
    era: ContainerEra,
    scripts: Option<(ContainerEra, Vec<u8>)>,
    sounds: Option<(ContainerEra, Vec<u8>)>,
) -> EffectNumbering {
    fn of<T: Decode>(id: DataId, held: Option<(ContainerEra, Vec<u8>)>) -> Option<T> {
        let (era, bytes) = held?;
        T::decode_payload_in(era, id, &bytes).ok()
    }
    let scripts = of(HUMAN_SCRIPT_TABLE, scripts);
    let sounds = of(HUMAN_SOUND_TABLE, sounds);
    EffectNumbering::of_tables(era, scripts.as_ref(), sounds.as_ref())
}

/// The numberings there are, and the lock's word for each; nothing for the last.
const WORDS: [(EffectNumbering, Option<&str>); 3] = [
    (EffectNumbering::LATER, None),
    (EffectNumbering::BEFORE_JULY_2012, Some("before-july-2012")),
    (EffectNumbering::EARLIER, Some("before-may-2006")),
];

pub(super) fn word_of(n: EffectNumbering) -> Result<Option<&'static str>, String> {
    let its = WORDS.iter().find(|(known, _)| *known == n);
    its.map(|(_, word)| *word)
        .ok_or_else(|| "its sounds and scripts are numbered as in no month".to_owned())
}

pub(super) fn of_word(word: Option<&str>) -> Result<EffectNumbering, String> {
    let its = WORDS.iter().find(|(_, known)| *known == word);
    its.map(|(n, _)| *n).ok_or_else(|| {
        let word = word.unwrap_or_default();
        format!("{word:?} is no numbering of sounds and scripts")
    })
}

impl Thing {
    /// Whether it names sounds or scripts by their numbers.
    pub(super) const fn numbers_effects(&self) -> bool {
        matches!(
            self,
            Self::Setup(_)
                | Self::Animation(_)
                | Self::Sounds(_)
                | Self::Script(_)
                | Self::Scripts(_)
        )
    }

    /// Give the sounds and scripts it names by their numbers in `from` those of `to`. What `to`
    /// has no number for goes, and is said.
    pub(super) fn renumber_effects(
        &mut self,
        from: EffectNumbering,
        to: EffectNumbering,
    ) -> Vec<What> {
        let mut gone = BTreeSet::new();
        if from == to {
            return Vec::new();
        }
        let mut sound = |n: &mut u32| match to.sound_in_files(from.sound_from_files(*n)) {
            Some(there) => {
                *n = there;
                true
            }
            None => {
                gone.insert(What::Sound(*n));
                false
            }
        };
        let mut hook = |h: &mut AnimHook| match &mut h.data {
            HookData::SoundTable { sound_type } => sound(sound_type),
            _ => true,
        };
        match self {
            Self::Setup(s) => {
                for f in s.placement_frames.values_mut() {
                    f.hooks.retain_mut(&mut hook);
                }
            }
            Self::Animation(a) => {
                for f in &mut a.part_frames {
                    f.hooks.retain_mut(&mut hook);
                }
            }
            Self::Script(s) => s.script_data.retain_mut(|step| hook(&mut step.hook)),
            Self::Sounds(t) => renumber_sounds(t, sound),
            Self::Scripts(t) => renumber_scripts(t, |n| {
                let there = to.script_in_files(from.script_from_files(n));
                if there.is_none() {
                    gone.insert(What::Script(n));
                }
                there
            }),
            _ => {}
        }
        gone.into_iter().collect()
    }
}

/// `number` gives a row its new number, or says that it goes.
fn renumber_sounds(t: &mut SoundTable, mut number: impl FnMut(&mut u32) -> bool) {
    let mut gone = BTreeSet::new();
    // The first is the table itself, and is no sound.
    for (at, row) in (0u32..).zip(&mut t.nodes).skip(1) {
        if !number(&mut row.key) {
            gone.insert(at);
        }
    }
    for row in &mut t.nodes {
        row.children.retain(|at| !gone.contains(at));
    }
}

fn renumber_scripts(t: &mut PhysicsScriptTable, mut number: impl FnMut(u32) -> Option<u32>) {
    let rows = std::mem::take(&mut t.script_table);
    let there = rows
        .into_iter()
        .filter_map(|(n, its)| Some((number(n)?, its)));
    t.script_table = there.collect();
}
