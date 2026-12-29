//! The quests counted for the whole server and the events remembered over a restart
//! ([`empyrean_content::server_marks`]), checked as a fold goes up the layers: each mark on a row
//! it can work with, and each remembered event ended by a later month or said to stay for good.

use std::collections::{BTreeMap, BTreeSet};

use dereth_pack::lineage::{Migrate, MigrateTo};
use empyrean_content::server_marks::{RememberedEvent, ServerQuest};
use empyrean_content::world_migrations::Forgotten;
use empyrean_content::WorldContent;
use empyrean_entity::enums::{EmoteType, PropertyString};

/// A remembered event as its marking layer had it.
#[derive(Debug, Clone)]
struct Remembered {
    layer: usize,
    state: i32,
    /// A later layer changes its state, forgets it, or marks it no more.
    ended: bool,
}

/// What the layers so far marked.
#[derive(Debug, Default, Clone)]
pub(crate) struct Watch {
    quests: BTreeSet<String>,
    events: BTreeMap<String, Remembered>,
    /// The errors of the layer below, which are not said again.
    below: BTreeSet<String>,
}

impl Watch {
    /// The errors in the lines of layer `n` that forget something.
    pub(crate) fn forgets(&mut self, migrations: &[Migrate]) -> Vec<String> {
        let mut out = Vec::new();
        for m in migrations.iter().filter(|m| m.to == MigrateTo::Forgotten) {
            let at = format!("migrations.toml line {}: {}", m.at.line, m.item);
            let known = match Forgotten::parse(&m.item) {
                None => {
                    out.push(format!("{at}: only a quest or an event is forgotten"));
                    continue;
                }
                Some(Forgotten::Quest(name)) => self.quests.contains(&name),
                Some(Forgotten::Event(name)) => match self.events.get_mut(&name) {
                    Some(e) => {
                        e.ended = true;
                        true
                    }
                    None => false,
                },
            };
            if !known {
                out.push(format!(
                    "{at}: no layer below has the server remember anything of it"
                ));
            }
        }
        out
    }

    /// The errors of `c`, the world at layer `n`, that the world below it didn't have. Asked
    /// after [`Watch::forgets`] of the same layer.
    pub(crate) fn world(&mut self, n: usize, c: &WorldContent) -> Vec<String> {
        let marks = &c.marks;
        let mut out = Vec::new();
        for q in &c.quests {
            if marks.quest(&q.name) == Some(ServerQuest::First)
                && q.max_solves < 0
                && q.min_delta == 0
            {
                out.push(format!(
                    "quest {}: server = \"first\" needs max_solves or min_delta: it has no first",
                    q.name.to_lowercase()
                ));
            }
        }
        if marks.quests.values().any(|m| *m == ServerQuest::First) {
            out.extend(stamped(c));
        }
        let states: BTreeMap<String, i32> = c
            .events
            .iter()
            .filter(|e| marks.remembers(&e.name))
            .map(|e| {
                if e.start_time > 0 || e.end_time > 0 {
                    out.push(format!(
                        "event {}: a remembered event has no start or end time",
                        e.name.to_lowercase()
                    ));
                }
                (e.name.to_lowercase(), e.state)
            })
            .collect();
        for (name, e) in &mut self.events {
            e.ended |= states.get(name) != Some(&e.state);
        }
        for (name, state) in states {
            let again = self.events.get(&name).is_none_or(|e| e.ended);
            if again {
                self.events.insert(
                    name,
                    Remembered {
                        layer: n,
                        state,
                        ended: false,
                    },
                );
            }
        }
        self.events.retain(|name, e| {
            // Said to stay: nothing need end it.
            if marks.events.get(name) == Some(&RememberedEvent::ForGood) {
                e.ended = true;
            }
            true
        });
        self.quests.extend(marks.quests.keys().cloned());
        let new = out
            .iter()
            .filter(|e| !self.below.contains(*e))
            .cloned()
            .collect();
        self.below = out.into_iter().collect();
        new
    }

    /// The remembered events no layer above their own ends, each with the layer that marks it.
    /// Asked of a whole world, whose last layer is `last`: one marked there has no later month yet.
    pub(crate) fn never_ended(&self, last: usize) -> Vec<(usize, String)> {
        self.events
            .iter()
            .filter(|(_, e)| !e.ended && e.layer < last)
            .map(|(name, e)| {
                (
                    e.layer,
                    format!(
                        "event {name}: remembered, and no later month changes its state or forgets \
                         it; if that is meant, remembered = \"for_good\""
                    ),
                )
            })
            .collect()
    }
}

/// The scripts that stamp a quest only the first may have, without asking whether it is still to
/// be had. An item's own script may: the item was claimed as it was picked up.
fn stamped(c: &WorldContent) -> Vec<String> {
    let base = |name: &str| name.split('@').next().unwrap_or_default().to_lowercase();
    let mut out = BTreeSet::new();
    for w in &c.weenies {
        let own = w
            .weenie_properties_string
            .iter()
            .find(|s| s.r#type == PropertyString::Quest.0)
            .map(|s| base(&s.value));
        for a in w
            .weenie_properties_emote
            .iter()
            .flat_map(|e| &e.weenie_properties_emote_action)
        {
            if a.r#type.cast_signed() != EmoteType::StampQuest.0 {
                continue;
            }
            let name = base(a.message.as_deref().unwrap_or_default());
            if c.marks.quest(&name) == Some(ServerQuest::First) && own.as_ref() != Some(&name) {
                out.insert(format!(
                    "weenie {}: StampQuest of {name}, which only the first may have: UpdateQuest \
                     asks and claims it",
                    w.class_id
                ));
            }
        }
    }
    out.into_iter().collect()
}
