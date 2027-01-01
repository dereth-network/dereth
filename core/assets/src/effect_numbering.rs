//! The data files' physics script and sound numbers.
//!
//! A physics script table and a sound table key their rows by a number, and a message or a spell
//! names a row by that number. Two patches moved those numbers. Files from before May 2006 have no
//! row for script 30 (the second black skill drop), so every later script from 31 up is one lower
//! in them. July 2012 put 21 background sounds in at 0x76, the roar to the last thunder, so files
//! from before it have every sound that came after those 0x15 lower. Neither patch is the one that replaced `portal.dat` with the `client_*.dat`
//! files, so the numbering of a set of files is told from its own human tables
//! ([`EffectNumbering::of_store`]).
//!
//! A client looks up what it receives as sent, so whoever names a later number on older files says
//! it in their numbering first: a server working in later numbers when it sends, the client for the
//! scripts it asks for itself. A spell table names its effects as the script tables beside it do.

use dereth_dat::{ContainerEra, RetailDatStore};
use dereth_primitives::DataId;

use crate::audio::SoundTable;
use crate::motion::PhysicsScriptTable;
use crate::tables::SpellBase;
use crate::Decode as _;

/// The human script table, which every set of files has; the scripts' numbering is told from it.
pub const HUMAN_SCRIPT_TABLE: DataId = DataId(0x3400_0004);
/// The human sound table, which every set of files has; the sounds' numbering is told from it.
pub const HUMAN_SOUND_TABLE: DataId = DataId(0x2000_0001);

/// The script number earlier files have no row for.
const SCRIPT_MISSING: u32 = 30;
/// The script that hides an object: the human table's last row before a gap in both numberings.
const HIDE: u32 = 118;
/// The first sound that sits lower in earlier files, and every later one does.
///
/// The files' tables show it for 0x8B to 0x9A and for 0xCA to 0xCC. No table of any month has a
/// sound from 0x9B to 0xC9 by the later numbers, so those are taken to have moved with the rest.
const FIRST_MOVED_SOUND: u32 = 0x8B;
/// How far lower they sit: as many as the sounds before them that earlier files don't have.
const SOUND_SHIFT: u32 = 0x15;
/// The first of the sounds earlier files don't have.
const FIRST_NEW_SOUND: u32 = FIRST_MOVED_SOUND - SOUND_SHIFT;

/// How a set of files numbers its physics scripts and its sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EffectNumbering {
    earlier_scripts: bool,
    earlier_sounds: bool,
}

impl EffectNumbering {
    /// The end-of-retail files' numbers.
    pub const LATER: Self = Self {
        earlier_scripts: false,
        earlier_sounds: false,
    };
    /// The numbers from May 2006 to June 2012, when the scripts had moved and the sounds had not.
    pub const BEFORE_JULY_2012: Self = Self {
        earlier_scripts: false,
        earlier_sounds: true,
    };
    /// The `portal.dat` files' numbers.
    pub const EARLIER: Self = Self {
        earlier_scripts: true,
        earlier_sounds: true,
    };

    /// The numbering of the files of `era` that hold these human tables. A file without one, or
    /// with one that has none of the rows that tell, numbers as the files of its era mostly do.
    #[must_use]
    pub fn of_tables(
        era: ContainerEra,
        scripts: Option<&PhysicsScriptTable>,
        sounds: Option<&SoundTable>,
    ) -> Self {
        let earlier = |moved: u32, lower: u32, has: &dyn Fn(u32) -> bool| {
            if has(moved) {
                false
            } else {
                has(lower) || era == ContainerEra::Classic
            }
        };
        Self {
            earlier_scripts: earlier(HIDE, HIDE - 1, &|n| {
                scripts.is_some_and(|t| t.script_table.contains_key(&n))
            }),
            earlier_sounds: earlier(FIRST_MOVED_SOUND, FIRST_NEW_SOUND, &|n| {
                sounds.is_some_and(|t| t.nodes.iter().any(|row| row.key == n))
            }),
        }
    }

    /// The numbering of the files of `era` whose records `read` gives.
    pub fn read(era: ContainerEra, read: impl Fn(DataId) -> Option<Vec<u8>>) -> Self {
        let scripts = read(HUMAN_SCRIPT_TABLE)
            .and_then(|b| PhysicsScriptTable::decode_payload_in(era, HUMAN_SCRIPT_TABLE, &b).ok());
        let sounds = read(HUMAN_SOUND_TABLE)
            .and_then(|b| SoundTable::decode_payload_in(era, HUMAN_SOUND_TABLE, &b).ok());
        Self::of_tables(era, scripts.as_ref(), sounds.as_ref())
    }

    /// The numbering of `store`'s world files.
    #[must_use]
    pub fn of_store(store: &RetailDatStore) -> Self {
        Self::read(store.era(), |id| store.portal().read(id).ok())
    }

    /// Whether these files number their scripts as the files `other` do, whatever their sounds.
    #[must_use]
    pub const fn numbers_scripts_as(self, other: Self) -> bool {
        self.earlier_scripts == other.earlier_scripts
    }

    /// The number these files give the later script `script`; `None` when they have no such row.
    #[must_use]
    pub const fn script_in_files(self, script: u32) -> Option<u32> {
        if !self.earlier_scripts || script < SCRIPT_MISSING {
            Some(script)
        } else if script == SCRIPT_MISSING {
            None
        } else {
            Some(script - 1)
        }
    }

    /// The later number of the script that these files number `script`.
    #[must_use]
    pub const fn script_from_files(self, script: u32) -> u32 {
        if self.earlier_scripts && script >= SCRIPT_MISSING {
            script + 1
        } else {
            script
        }
    }

    /// The number these files give the later sound `sound`; `None` when they have no such row.
    #[must_use]
    pub const fn sound_in_files(self, sound: u32) -> Option<u32> {
        if !self.earlier_sounds || sound < FIRST_NEW_SOUND {
            Some(sound)
        } else if sound < FIRST_MOVED_SOUND {
            None
        } else {
            Some(sound - SOUND_SHIFT)
        }
    }

    /// The later number of the sound that these files number `sound`.
    #[must_use]
    pub const fn sound_from_files(self, sound: u32) -> u32 {
        if self.earlier_sounds && sound >= FIRST_NEW_SOUND {
            sound + SOUND_SHIFT
        } else {
            sound
        }
    }

    /// Put `spell`'s caster, target and fizzle effects, as these files number them, into the
    /// numbers of the files `to`. An effect those have no row for becomes none.
    pub fn renumber_spell(self, spell: &mut SpellBase, to: Self) {
        for effect in [
            &mut spell.caster_effect,
            &mut spell.target_effect,
            &mut spell.fizzle_effect,
        ] {
            *effect = to
                .script_in_files(self.script_from_files(*effect))
                .unwrap_or(0);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the arithmetic; the data files' own rows are checked where they are read)
    use std::collections::BTreeMap;

    use super::*;
    use crate::audio::SoundTableNode;

    fn scripts(rows: &[u32]) -> PhysicsScriptTable {
        PhysicsScriptTable {
            id: HUMAN_SCRIPT_TABLE,
            script_table: rows
                .iter()
                .map(|&n| (n, Vec::new()))
                .collect::<BTreeMap<_, _>>(),
        }
    }

    fn sounds(rows: &[u32]) -> SoundTable {
        SoundTable {
            id: HUMAN_SOUND_TABLE,
            nodes: rows
                .iter()
                .map(|&key| SoundTableNode {
                    key,
                    data: Vec::new(),
                    children: Vec::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn later_files_keep_every_number() {
        for n in [0, 30, 31, 0x73, 0x8F, 0xCC] {
            let later = EffectNumbering::LATER;
            assert_eq!(later.script_in_files(n), Some(n));
            assert_eq!(later.script_from_files(n), n);
            assert_eq!(later.sound_in_files(n), Some(n));
            assert_eq!(later.sound_from_files(n), n);
        }
    }

    #[test]
    fn older_files_have_no_script_30_and_number_the_later_ones_one_lower() {
        let earlier = EffectNumbering::EARLIER;
        assert_eq!(earlier.script_in_files(29), Some(29));
        assert_eq!(earlier.script_in_files(30), None);
        assert_eq!(earlier.script_in_files(31), Some(30));
        assert_eq!(earlier.script_in_files(0x73), Some(0x72));
        for later in [0, 29, 31, 0x73, 0x8D] {
            let files = earlier.script_in_files(later).expect("a row");
            assert_eq!(earlier.script_from_files(files), later);
        }
    }

    #[test]
    fn older_files_lack_21_sounds_and_number_every_later_one_0x15_lower() {
        let earlier = EffectNumbering::EARLIER;
        assert_eq!(earlier.sound_in_files(0x75), Some(0x75));
        for new in [0x76, 0x80, 0x8A] {
            assert_eq!(earlier.sound_in_files(new), None);
        }
        for (later, files) in [
            (0x8B, 0x76),
            (0x8F, 0x7A),
            (0x97, 0x82),
            (0x9A, 0x85),
            // The three that came in December 2010.
            (0xCA, 0xB5),
            (0xCB, 0xB6),
            (0xCC, 0xB7),
            // In no table of any month: taken to have moved with those around them.
            (0x9B, 0x86),
            (0xC9, 0xB4),
        ] {
            assert_eq!(earlier.sound_in_files(later), Some(files), "{later:#X}");
            assert_eq!(earlier.sound_from_files(files), later, "{files:#X}");
        }
        assert_eq!(earlier.sound_from_files(0x75), 0x75);
    }

    #[test]
    fn scripts_and_sounds_are_told_apart_from_the_rows_the_files_hold() {
        use ContainerEra::{Classic, Modern};
        let (old_scripts, new_scripts) = (scripts(&[0x74, 0x75]), scripts(&[0x75, 0x76]));
        let (old_sounds, new_sounds) = (sounds(&[0x76, 0x7A]), sounds(&[0x8B, 0x8F]));
        let of = |era, a, b| EffectNumbering::of_tables(era, Some(a), Some(b));
        for era in [Classic, Modern] {
            assert_eq!(of(era, &old_scripts, &old_sounds), EffectNumbering::EARLIER);
            assert_eq!(of(era, &new_scripts, &new_sounds), EffectNumbering::LATER);
        }
        // May 2006 to June 2012: the scripts had moved and the sounds had not.
        let between = of(Modern, &new_scripts, &old_sounds);
        assert_eq!(between.script_in_files(118), Some(118));
        assert_eq!(between.sound_in_files(0x8B), Some(0x76));
    }

    #[test]
    fn files_without_the_rows_that_tell_number_as_their_kind_does() {
        let of = |era| EffectNumbering::of_tables(era, None, Some(&sounds(&[1])));
        assert_eq!(of(ContainerEra::Classic), EffectNumbering::EARLIER);
        assert_eq!(of(ContainerEra::Modern), EffectNumbering::LATER);
    }
}
