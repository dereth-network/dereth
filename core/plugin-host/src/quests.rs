//! The character's contracts as the game's quest tracker keeps them (`quests`): each one as a
//! plugin reads it, joined to the game's record of it, with its timers aged on the game's clock.
//!
//! The server sends each timer as the seconds it had left when it sent it, and the client stamps
//! the record as it arrives. A read ages both from that stamp; the instant each timer runs out, on
//! the game's clock (`time.unix`), is fixed once per record received ([`Anchors`]), so it reads the
//! same at every read until the server sends the contract again.

use std::collections::BTreeMap;

use dereth_client_contract::view::{ContractRecord, GameView};
use dereth_client_model::quests::{self, stage, Contract, ContractTracker};
use dereth_client_runtime::frame_hook::HookFrame;
use dereth_plugin_api::Value;
use dereth_primitives::ServerTime;

/// When each held contract's record arrived on the game's clock (`time.unix`), fixed the first
/// frame it is seen and kept until the server sends the contract again.
#[derive(Debug, Default)]
pub struct Anchors {
    /// By contract: the record's receipt stamp, and the game's Unix time at that stamp.
    at: BTreeMap<u32, (u64, f64)>,
}

impl Anchors {
    /// Take in the frame's contracts: a record not seen before is anchored to the game's clock as
    /// it stands now, less the time since it arrived; a contract no longer held is forgotten.
    pub fn refresh(&mut self, frame: &HookFrame<'_>) {
        let trackers = frame.world.contract_trackers();
        self.at.retain(|id, _| trackers.contains_key(id));
        for (id, t) in trackers {
            let stamp = t.time_of_server_update.to_bits();
            if self.at.get(id).is_none_or(|(s, _)| *s != stamp) {
                self.at.insert(*id, (stamp, unix_at_receipt(frame, t)));
            }
        }
    }

    /// The game's Unix time when contract `id`'s record arrived, worked out now if this frame has
    /// not anchored it yet.
    fn of(&self, frame: &HookFrame<'_>, id: u32, t: &ContractTracker) -> f64 {
        match self.at.get(&id) {
            Some((stamp, at)) if *stamp == t.time_of_server_update.to_bits() => *at,
            _ => unix_at_receipt(frame, t),
        }
    }
}

/// The game's Unix time when `t` arrived: now, less the time since its stamp.
#[allow(clippy::cast_precision_loss)] // Unix seconds are well inside an f64's whole numbers
fn unix_at_receipt(frame: &HookFrame<'_>, t: &ContractTracker) -> f64 {
    frame.world.scroll.now_unix as f64 - age(frame, t)
}

/// Seconds since `t` arrived, on the frame's clock (the one the client stamped it with).
fn age(frame: &HookFrame<'_>, t: &ContractTracker) -> f64 {
    (frame.server_time - t.time_of_server_update).max(0.0)
}

/// The record's text and flags as the game's formatters read a contract.
fn contract(r: &ContractRecord) -> Contract {
    Contract {
        contract_name: r.name.clone(),
        description: r.description.clone(),
        description_progress: r.progress.clone(),
        name_npc_start: r.start_npc.clone(),
        name_npc_end: r.end_npc.clone(),
        // The formatters ask only whether the record names these.
        questflag_timer: if r.timed { "timer" } else { "" }.to_owned(),
        questflag_repeat_time: if r.repeats { "repeat" } else { "" }.to_owned(),
        ..Contract::default()
    }
}

/// Seconds to a thousandth.
fn ms(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The instant `secs` after `from`, as whole Unix seconds.
#[allow(clippy::cast_possible_truncation)] // a timer of a few hundred thousand years at most
fn unix(from: f64, secs: f64) -> i64 {
    (from + secs).round() as i64
}

/// One held contract as `quests.get` answers it: `record` is the game's record of it, when the
/// host has one; `unix_at` the game's Unix time when it arrived, and `now` the frame's clock.
#[must_use]
pub fn value(
    id: u32,
    t: &ContractTracker,
    record: Option<&ContractRecord>,
    now: f64,
    unix_at: f64,
) -> Value {
    let age = (now - t.time_of_server_update).max(0.0);
    let ready_in = Some(t.time_when_repeats - age).filter(|r| *r > 0.0);
    let timer_left =
        Some(t.time_when_done - age).filter(|r| *r > 0.0 && record.is_none_or(|c| c.timed));
    let repeats = record.is_some_and(|c| c.repeats);
    let state = match t.contract_stage {
        stage::AVAILABLE => "available",
        stage::IN_PROGRESS => "in_progress",
        s if s >= stage::FIRST_SUBSTAGE => "in_progress",
        // A repeat timer that ran out puts the contract back on offer, as the game's panel reads
        // it; with none sent, only a contract whose record names a repeat time can be done again.
        stage::DONE if ready_in.is_some() => "waiting",
        stage::DONE if t.time_when_repeats > 0.0 || repeats => "available",
        stage::DONE => "done",
        _ => "other",
    };
    let game = record.map(contract).unwrap_or_default();
    let fmt = |s: f64| {
        dereth_client_contract::journal::delta_time_to_string(i64::from(
            dereth_primitives::num::to_i32_f64(s),
        ))
    };
    let status = quests::fill_progress_string(t, &game, ServerTime(now), &fmt);
    let text = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    let mut v = Value::map()
        .with("id", id)
        .with("stage", t.contract_stage)
        .with("state", state)
        .with(
            "step",
            (t.contract_stage >= stage::FIRST_SUBSTAGE)
                .then(|| t.contract_stage - stage::FIRST_SUBSTAGE),
        )
        .with("ready_in", ready_in.map(ms))
        .with(
            "ready_at",
            ready_in.map(|_| unix(unix_at, t.time_when_repeats)),
        )
        .with("timer_left", timer_left.map(ms))
        .with(
            "timer_ends_at",
            timer_left.map(|_| unix(unix_at, t.time_when_done)),
        )
        .with("name", record.and_then(|c| text(&c.name)))
        .with("description", record.and_then(|c| text(&c.description)))
        .with("status", text(&status));
    let Some(c) = record else {
        return v.with("contact", Value::Nil);
    };
    let end = quests::contact_is_the_end_npc(&game, t.contract_stage);
    let (contact, place) = if end {
        (&c.end_npc, c.end_place)
    } else {
        (&c.start_npc, c.start_place)
    };
    v = v.with("contact", text(contact));
    if let Some(p) = place {
        v = v.with("contact_place", crate::places::to_value(&p));
    }
    if let Some(p) = c.area_place {
        v = v.with("area_place", crate::places::to_value(&p));
    }
    v
}

/// Every contract the character holds, in id order, as `quests.list` answers them.
#[must_use]
pub fn list(frame: &HookFrame<'_>, anchors: &Anchors) -> Value {
    Value::List(
        frame
            .world
            .contract_trackers()
            .iter()
            .map(|(id, t)| one(frame, anchors, *id, t))
            .collect(),
    )
}

/// The held contract `id`, as `quests.get` answers it, or nil.
#[must_use]
pub fn get(frame: &HookFrame<'_>, anchors: &Anchors, id: u32) -> Value {
    frame
        .world
        .contract_trackers()
        .get(&id)
        .map_or(Value::Nil, |t| one(frame, anchors, id, t))
}

fn one(frame: &HookFrame<'_>, anchors: &Anchors, id: u32, t: &ContractTracker) -> Value {
    let view: &dyn GameView = frame.view;
    value(
        id,
        t,
        view.contract_record(id).as_ref(),
        frame.server_time,
        anchors.of(frame, id, t),
    )
}

/// What a frame's contracts show of each, for `quests.changed`: its stage, its two timers as sent
/// and its receipt stamp. A contract sent again differs at least in its stamp.
pub type Seen = BTreeMap<u32, [u64; 4]>;

/// The frame's contracts, as [`Seen`] keeps them.
#[must_use]
pub fn seen(frame: &HookFrame<'_>) -> Seen {
    frame
        .world
        .contract_trackers()
        .iter()
        .map(|(id, t)| {
            (
                *id,
                [
                    u64::from(t.contract_stage),
                    t.time_when_done.to_bits(),
                    t.time_when_repeats.to_bits(),
                    t.time_of_server_update.to_bits(),
                ],
            )
        })
        .collect()
}

/// `quests.changed`'s data between two frames' contracts, or `None` when nothing changed: the
/// contracts added, sent again and gone, each list in id order.
#[must_use]
pub fn changes(before: &Seen, now: &Seen) -> Option<Value> {
    let ids = |f: &dyn Fn(&u32) -> bool, from: &Seen| -> Vec<Value> {
        from.keys()
            .filter(|id| f(id))
            .map(|id| Value::from(*id))
            .collect()
    };
    let added = ids(&|id| !before.contains_key(id), now);
    let updated = ids(
        &|id| before.get(id).is_some_and(|b| Some(b) != now.get(id)),
        now,
    );
    let removed = ids(&|id| !now.contains_key(id), before);
    if added.is_empty() && updated.is_empty() && removed.is_empty() {
        return None;
    }
    Some(
        Value::map()
            .with("added", Value::List(added))
            .with("updated", Value::List(updated))
            .with("removed", Value::List(removed)),
    )
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the reading of one contract record as data; the conformance cases
    //! `quests/*` pin what a plugin reads through the host).

    use super::{changes, value, ContractRecord, ContractTracker, Seen};
    use dereth_plugin_api::Value;

    fn tracker(stage: u32, done: f64, repeats: f64, at: f64) -> ContractTracker {
        ContractTracker {
            contract_id: 7,
            contract_stage: stage,
            time_when_done: done,
            time_when_repeats: repeats,
            time_of_server_update: at,
            ..ContractTracker::default()
        }
    }

    fn record() -> ContractRecord {
        ContractRecord {
            name: "Rat Hunt".into(),
            description: "Kill ten rats.".into(),
            progress: "Rats killed: %d".into(),
            start_npc: "Ilsa".into(),
            end_npc: "Bram".into(),
            repeats: true,
            timed: true,
            ..ContractRecord::default()
        }
    }

    /// ACE's "no timer": the least time span, in seconds.
    const NONE: f64 = -9.2e11;

    #[test]
    fn a_done_contracts_repeat_timer_ages_from_its_receipt_and_its_end_stays_put() {
        let t = tracker(3, NONE, 3600.0, 100.0);
        let v = value(7, &t, Some(&record()), 160.0, 1_000_000.0);
        assert_eq!(v.get("state").as_str(), Some("waiting"));
        assert_eq!(v.get("ready_in").as_f64(), Some(3540.0));
        assert_eq!(v.get("ready_at").as_i64(), Some(1_003_600));
        assert_eq!(v.get("timer_left"), &Value::Nil);
        assert_eq!(v.get("contact").as_str(), Some("Ilsa"));
        let later = value(7, &t, Some(&record()), 3800.0, 1_000_000.0);
        assert_eq!(later.get("state").as_str(), Some("available"));
        assert_eq!(later.get("ready_in"), &Value::Nil);
        assert_eq!(later.get("status").as_str(), Some("Available"));
    }

    #[test]
    fn stage_three_with_no_timer_is_available_only_where_it_repeats() {
        let t = tracker(3, NONE, NONE, 0.0);
        let mut once = record();
        once.repeats = false;
        assert_eq!(
            value(7, &t, Some(&record()), 1.0, 0.0)
                .get("state")
                .as_str(),
            Some("available")
        );
        let v = value(7, &t, Some(&once), 1.0, 0.0);
        assert_eq!(v.get("state").as_str(), Some("done"));
        assert_eq!(v.get("status").as_str(), Some("Done"));
        // With no record, the host takes it as done.
        assert_eq!(
            value(7, &t, None, 1.0, 0.0).get("state").as_str(),
            Some("done")
        );
    }

    #[test]
    fn a_step_reads_its_own_words_and_a_contract_with_no_record_keeps_its_numbers() {
        let t = tracker(6, 30.0, NONE, 0.0);
        let v = value(7, &t, Some(&record()), 10.0, 500.0);
        assert_eq!(v.get("state").as_str(), Some("in_progress"));
        assert_eq!(v.get("step").as_i64(), Some(2));
        assert_eq!(v.get("status").as_str(), Some("Rats killed: 2"));
        assert_eq!(v.get("contact").as_str(), Some("Bram"));
        assert_eq!(v.get("timer_left").as_f64(), Some(20.0));
        assert_eq!(v.get("timer_ends_at").as_i64(), Some(530));
        let bare = value(7, &t, None, 10.0, 500.0);
        assert_eq!(bare.get("name"), &Value::Nil);
        assert_eq!(bare.get("status").as_str(), Some("In Progress"));
        assert_eq!(bare.get("timer_left").as_f64(), Some(20.0));
    }

    #[test]
    fn the_changes_between_two_frames_name_each_contract_once_in_id_order() {
        let before: Seen = [(1, [2, 0, 0, 1]), (2, [2, 0, 0, 1]), (3, [2, 0, 0, 1])].into();
        let now: Seen = [(2, [2, 0, 0, 1]), (3, [5, 0, 0, 2]), (9, [1, 0, 0, 2])].into();
        let c = changes(&before, &now).expect("a change");
        assert_eq!(c.to_json(), r#"{"added":[9],"removed":[1],"updated":[3]}"#);
        assert!(changes(&now, &now).is_none());
    }
}
