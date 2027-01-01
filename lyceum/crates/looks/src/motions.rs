//! The stances and the motions a body has by its motion table, and how it stands: what there is to
//! choose from for one that is looked at.
//!
//! A body plays them as one in the world does, by the client's own motion driver: into a stance or a
//! motion by the table's transition from the last, an action once and back to what it did before.

use dereth_animation::command::{self, MotionCommand, STANCES};
use dereth_animation::table::{MotionState, MotionTable};
use dereth_animation::MotionDriver;

/// What is asked of the body in the preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// To stand as it does when nothing is asked of it.
    Rest,
    /// To do these, one after another.
    Do(Vec<MotionCommand>),
}

/// How the body in the preview stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stands {
    pub stance: MotionCommand,
    /// What it does there until it is asked for something else.
    pub motion: MotionCommand,
    /// What it is doing once.
    pub action: Option<MotionCommand>,
}

impl Stands {
    /// How `body` stands; `None` for one with no motion table.
    #[must_use]
    pub fn of(body: &MotionDriver) -> Option<Self> {
        body.motion_table.table()?;
        let s = &body.motion_table.state;
        Some(Self {
            stance: s.style,
            motion: s.substate,
            action: s.actions.back().map(|a| a.motion),
        })
    }

    fn state(self) -> MotionState {
        MotionState {
            style: self.stance,
            substate: self.motion,
            substate_mod: 1.0,
            ..MotionState::default()
        }
    }
}

/// What a body can do from how it stands, each in the order of the game's own list of motions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// What it goes on doing.
    pub lasting: Vec<MotionCommand>,
    /// What it does once.
    pub once: Vec<MotionCommand>,
}

/// The stances `table` has a body stand in.
#[must_use]
pub fn stances(table: &MotionTable) -> Vec<MotionCommand> {
    let stands = |s: &MotionCommand| {
        let rest = table.style_default(*s);
        rest.is_some_and(|r| table.cycle(*s, r).is_some())
    };
    STANCES.into_iter().filter(stands).collect()
}

/// What a body that stands as `now` can do by `table`, in the stance it is in.
#[must_use]
pub fn choices(table: &MotionTable, now: Stands) -> Choices {
    let state = now.state();
    let link = |from, to| table.get_link(now.stance, from, 1.0, to, 1.0).is_some();
    let rest = table.style_default(now.stance);
    let mut out = Choices::default();
    for (_, c, _) in command::all() {
        if c.is_substate() {
            let cycle = table.cycle(now.stance, c);
            if cycle.is_some_and(|m| table.is_allowed(c, m, &state)) {
                out.lasting.push(c);
            }
        } else if c.is_action() {
            // At once, or by way of how it rests in the stance.
            let by_rest = rest.is_some_and(|r| link(now.motion, r) && link(r, c));
            if link(now.motion, c) || by_rest {
                out.once.push(c);
            }
        }
    }
    out
}

/// Whether `table` has motion `c` at all, in whatever stance.
#[must_use]
pub fn has(table: &MotionTable, c: MotionCommand) -> bool {
    let d = table.data();
    if c.is_style() {
        return table.style_default(c).is_some();
    }
    let ends = |key: &u32| key & 0x00FF_FFFF == c.ordinal() || key & 0xFFFF == c.ordinal();
    if c.is_substate() {
        return d.cycles.keys().any(ends);
    }
    d.links.values().any(|to| to.contains_key(&c.0))
        || (c.is_modifier() && d.modifiers.keys().any(ends))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what a body in a preview can be asked to do)
    use std::sync::Arc;

    use dereth_animation::data::{MotionData, MotionTableData};

    use super::*;

    const SIT: MotionCommand = MotionCommand::SITTING;
    const BOW: MotionCommand = MotionCommand::BOW_DEEP;
    const WAVE: MotionCommand = MotionCommand::WAVE;
    const CALM: MotionCommand = MotionCommand::NON_COMBAT;
    const SWORD: MotionCommand = MotionCommand::SWORD_COMBAT;
    const READY: MotionCommand = MotionCommand::READY;

    /// A body that stands and sits at peace, bows as it stands and waves as it sits, and stands
    /// with a sword.
    fn table() -> MotionTable {
        let mut d = MotionTableData {
            default_style: CALM,
            ..MotionTableData::default()
        };
        let some = MotionData::default;
        for (stance, motion) in [(CALM, READY), (CALM, SIT), (SWORD, READY)] {
            d.cycles.insert(MotionTable::key(stance, motion), some());
        }
        d.style_defaults.insert(CALM.0, READY);
        d.style_defaults.insert(SWORD.0, READY);
        // Names a rest it has no cycle for.
        d.style_defaults.insert(MotionCommand::MAGIC.0, SIT);
        for (from, to) in [(READY, BOW), (SIT, WAVE), (SIT, READY)] {
            let links = d.links.entry(MotionTable::key(CALM, from)).or_default();
            links.insert(to.0, some());
        }
        MotionTable::new(Arc::new(d))
    }

    fn standing(stance: MotionCommand, motion: MotionCommand) -> Stands {
        Stands {
            stance,
            motion,
            action: None,
        }
    }

    #[test]
    fn the_stances_are_those_the_table_has_a_body_rest_in() {
        let mut s = stances(&table());
        s.sort_unstable();
        assert_eq!(s, [CALM, SWORD]);
    }

    #[test]
    fn what_a_body_can_do_is_what_its_stance_has_and_what_it_has_a_way_to() {
        let t = table();
        let c = choices(&t, standing(CALM, READY));
        assert_eq!((c.lasting, c.once), (vec![READY, SIT], vec![BOW]));
        // Seated it waves at once, and gets up to bow.
        let c = choices(&t, standing(CALM, SIT));
        assert_eq!((c.lasting, c.once), (vec![READY, SIT], vec![BOW, WAVE]));
        let c = choices(&t, standing(SWORD, READY));
        assert_eq!((c.lasting, c.once), (vec![READY], vec![]));
    }

    #[test]
    fn a_table_has_a_motion_that_any_of_its_stances_has() {
        let t = table();
        for c in [SWORD, SIT, READY, BOW, WAVE] {
            assert!(has(&t, c), "{c:?}");
        }
        for c in [MotionCommand::SLASH_HIGH, MotionCommand::DEAD] {
            assert!(!has(&t, c), "{c:?}");
        }
    }
}
