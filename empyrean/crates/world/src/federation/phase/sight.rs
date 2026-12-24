//! Which phantoms each player's client holds.

use std::collections::{BTreeMap, BTreeSet};

use dereth_network_protocol::limits::{Bucket, Rate};
use dereth_network_protocol::phase::{block_of, blocks_in_sight, MAX_BLOCKED, MAX_BLOCKS};
use dereth_physics::PhysHandle;
use dereth_primitives::space::{Frame, Quat, Vec3};
use dereth_primitives::{CellId, ObjectId, Position as PPosition};
use empyrean_entity::ObjectGuid;
use empyrean_net::SessionId;

use super::ground::{aimed, spot_of};
use super::local::{phased_at, sees_outdoors, unseen};
use super::motion::distance_sq;
use super::phantom::{fresh, Body, HeldShown, Phantom, Viewer};
use super::wire::{self, Pen};
use super::{blocks, stand_in_shown, with};
use crate::managers::player_manager;
use crate::network::game_messages::game_message::enqueue_send;
use crate::physics::object_maint::{self, DESTRUCTION_TIME};
use crate::physics::phys_ext;
use crate::World;

/// A phantom a client holds already counts as this much nearer than it is, in meters, when there are
/// more than it may hold: another takes its place only once it is clearly nearer.
const HELD_NEARER: f64 = 5.0;

/// How many names new to this world phasing may bring from each other world: at once, and then an
/// hour.
const NEW_NAMES: Rate = Rate {
    burst: 1_000.0,
    per_sec: 1_000.0 / 3_600.0,
};

/// How long a phantom that could not be named waits before it is tried again, in seconds, and how
/// often the log says so.
const NAME_AGAIN_SECS: f64 = 5.0;
const NAME_LOG_SECS: f64 = 60.0;

/// How often, at most, a phantom is created again for a client that asks for it, in seconds: an
/// honest client asks every 20 seconds while it lacks one.
const RESEND_SECS: f64 = 5.0;

/// How many stand-in ids of phantoms a player was shown are kept for it, at most ([`was_shown`]).
const MOST_SHOWN_KEPT: usize = 10_000;

/// How often the log says that this world's players see more blocks than the hub takes, in seconds.
const VIEW_LOG_SECS: f64 = 3_600.0;

/// What one local player's client holds.
#[derive(Debug, Default)]
pub(super) struct Sight {
    holds: Vec<Hold>,
    /// The id of what its player selected last, a phantom or anything else.
    selected: u32,
    /// The stand-in ids of every phantom its client was shown since its player came into the world.
    shown: BTreeSet<u32>,
    /// When each phantom it holds was last created for it again at its client's asking
    /// ([`describe_again`]).
    resent: BTreeMap<usize, f64>,
}

#[derive(Debug, Clone, Copy)]
struct Hold {
    slot: usize,
    /// Since when it has been out of the player's sight, while it is.
    out: Option<f64>,
}

impl Sight {
    pub fn slots(&self) -> impl Iterator<Item = usize> + '_ {
        self.holds.iter().map(|h| h.slot)
    }

    /// Whether `p` is what its player selected last.
    fn selected(&self, p: &Phantom) -> bool {
        p.body.id.is_some_and(|id| id.0 == self.selected)
    }
}

/// Where a local player's body stands, in its cell, with the body.
pub(super) fn stands(w: &World, player: ObjectGuid) -> Option<(PhysHandle, PPosition)> {
    let h = w.objects.get(player)?.phys?;
    let cell = phys_ext::cur_cell(w, h)?;
    let at = phys_ext::position(w, h)?;
    Some((h, PPosition { cell, ..at }))
}

/// The blocks this world's players see phantoms in, those its operator keeps out left out, and the
/// worlds the operator blocks: what the hub is told (`phase.view`). A character its own world shows
/// to nobody does not count, so that no other world can tell there is somebody. Of more blocks than
/// the hub takes, those the players stand in go before those around them.
pub(super) fn view(w: &mut World, t: f64) -> (Vec<u16>, Vec<String>) {
    let (mut own, mut around) = (BTreeSet::new(), BTreeSet::new());
    for player in player_manager::get_all_online(w) {
        if let Some((_, at)) = stands(w, player).filter(|_| !unseen(w, player)) {
            let cell = at.cell.0;
            if phased_at(w, player.full(), cell) {
                own.insert(block_of(cell));
                around.extend(blocks_in_sight(cell, sees_outdoors(w, cell)));
            }
        }
    }
    let f = &mut w.federation;
    let off = &f.settings.phasing.off_blocks;
    around.retain(|b| !off.contains(b));
    let all = around.len();
    let blocks = most_of(&own, around, MAX_BLOCKS);
    if all > MAX_BLOCKS && t >= f.phase.view_log_at {
        f.phase.view_log_at = t + VIEW_LOG_SECS;
        log::info!(
            "Dereth Network: this world's players see {all} land blocks, more than the {MAX_BLOCKS} phasing takes: some of those around them show no players of other worlds"
        );
    }
    let worlds = f.store.blocked.iter();
    let blocked = worlds
        .filter(|k| dereth_network_protocol::address::is_network_slug(k))
        .take(MAX_BLOCKED)
        .cloned()
        .collect();
    (blocks, blocked)
}

/// At most `most` of the blocks `around`, in their order: those among `own` before any other.
fn most_of(own: &BTreeSet<u16>, around: BTreeSet<u16>, most: usize) -> Vec<u16> {
    let (first, then): (Vec<u16>, Vec<u16>) = around.into_iter().partition(|b| own.contains(b));
    let mut blocks: Vec<u16> = first.into_iter().chain(then).take(most).collect();
    blocks.sort_unstable();
    blocks
}

/// Brings a player's client up to date with what it is to hold: a phantom that came into its
/// player's sight is created, one that left it is deleted. Nothing changes while the player has no
/// body in the world.
pub(super) fn refresh(w: &mut World, t: f64, player: ObjectGuid) {
    let c = player.full();
    let (Some((mover, at)), Some(session)) =
        (stands(w, player), player_manager::player_session(w, player))
    else {
        return;
    };
    let wanted = if phased_at(w, c, at.cell.0) {
        in_sight(w, t, c, &at)
    } else {
        Vec::new()
    };
    let seen = &w.federation.phase.seen;
    let held: Vec<usize> = seen.get(&c).into_iter().flat_map(Sight::slots).collect();
    if held.is_empty() && wanted.is_empty() {
        return;
    }
    for &slot in &held {
        if !wanted.iter().any(|h| h.slot == slot) {
            with(w, slot, |w, p| hide(w, slot, p, c));
        }
    }
    for hold in &wanted {
        if !held.contains(&hold.slot) {
            with(w, hold.slot, |w, p| {
                show(w, t, hold.slot, p, (c, session), mover);
            });
        }
    }
    if let Some(s) = w.federation.phase.seen.get_mut(&c) {
        for h in &mut s.holds {
            h.out = wanted.iter().find(|n| n.slot == h.slot).and_then(|n| n.out);
        }
    }
}

/// The phantoms a player's client is to hold, its player standing at `at`: those of characters it
/// does not squelch nor the operator blocks, standing where its player's create set takes them in or
/// did a moment ago (as long as the world keeps its own players' bodies there, so that one at the
/// edge of it does not come and go), the nearest first when there are more than the operator's
/// number; the one its player has selected before any.
fn in_sight(w: &World, t: f64, c: u32, at: &PPosition) -> Vec<Hold> {
    let ph = &w.federation.phase;
    let its = w.federation.store.characters.get(&c);
    let seen = ph.seen.get(&c);
    let holds: &[Hold] = seen.map_or(&[], |s| &s.holds);
    let land = w.physics.land();
    let [bx, by] = block_of(at.cell.0).to_be_bytes();
    let mut found: Vec<(f64, Hold)> = Vec::new();
    for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
        let (Some(x), Some(y)) = (bx.checked_add_signed(dx), by.checked_add_signed(dy)) else {
            continue;
        };
        for n in ph.phantoms.standing_in(u16::from_be_bytes([x, y])) {
            let [px, py, pz] = n.at;
            let there = PPosition::new(
                CellId(n.cell),
                Frame::new(Vec3::new(px, py, pz), Quat::IDENTITY),
            );
            let held = holds.iter().find(|h| h.slot == n.slot);
            let out = if object_maint::create_set_contains(land, at, &there) {
                None
            } else {
                match held {
                    Some(h) if t - h.out.unwrap_or(t) < f64::from(DESTRUCTION_TIME) => {
                        h.out.or(Some(t))
                    }
                    _ => continue,
                }
            };
            let Some(p) = ph.phantoms.get(n.slot) else {
                continue;
            };
            let world = p.who.world();
            if matches!(p.spot, Some(None))
                || blocks(w, world, &p.key)
                || its.is_some_and(|r| r.squelches(world, &p.key))
            {
                continue;
            }
            let far = if seen.is_some_and(|s| s.selected(p)) {
                f64::NEG_INFINITY
            } else {
                let d = distance_sq(at, &there).sqrt();
                held.map_or(d, |_| d - HELD_NEARER)
            };
            found.push((far, Hold { slot: n.slot, out }));
        }
    }
    let most = w.federation.settings.phasing.most;
    if found.len() > most {
        found.select_nth_unstable_by(most, |a, b| {
            a.0.total_cmp(&b.0).then_with(|| a.1.slot.cmp(&b.1.slot))
        });
        found.truncate(most);
    }
    found.into_iter().map(|(_, h)| h).collect()
}

/// A phantom comes to a player's client: created where its character is by now, as a new object when
/// no client holds it yet. Not when this world shows it nowhere there, or has no name for it.
fn show(
    w: &mut World,
    t: f64,
    slot: usize,
    p: &mut Phantom,
    (character, session): (u32, SessionId),
    mover: PhysHandle,
) {
    let Some(spot) = spot_of(w, t, p, mover) else {
        return;
    };
    let new = p.body.viewers.is_empty();
    if new {
        let Some(id) = name(w, t, p) else {
            return;
        };
        p.body = Body {
            id: Some(id),
            made_at: f64::NEG_INFINITY,
            took_off: f64::NEG_INFINITY,
            ..Body::default()
        };
        w.federation.phase.phantoms.name(id, slot);
        dress(w, slot, p);
        p.body.falls = p.airborne() || spot.walkable;
    }
    let at = aimed(w, t, p, spot, mover);
    if new {
        p.sent(at.at, t);
    }
    p.body.viewers.push(Viewer {
        character,
        session,
        far: false,
        unplayed: false,
    });
    let sight = w.federation.phase.seen.entry(character).or_default();
    sight.holds.push(Hold { slot, out: None });
    if let Some(id) = p.body.id {
        // Bounded however many a player is shown in one stay: one forgotten is only an id it can no
        // longer name.
        if sight.shown.len() >= MOST_SHOWN_KEPT {
            sight.shown.clear();
        }
        sight.shown.insert(id.0);
    }
    for m in wire::creates(p, &Pen::of(w), &at.at) {
        enqueue_send(w, session, m);
    }
}

/// What the clients that hold `p` are to see of it: its look and what it holds, as this world shows
/// them, as new objects.
pub(super) fn dress(w: &mut World, slot: usize, p: &mut Phantom) {
    let ph = &mut w.federation.phase;
    p.body.seq = fresh(ph.phantoms.next_instance());
    p.body.shown = p.look.as_ref().map(|look| ph.files.look(&w.dats, look));
    for h in std::mem::take(&mut p.body.held).into_values() {
        ph.phantoms.put_away(h.id);
    }
    for item in ph.files.held(&w.dats, &p.held) {
        if let Some(id) = ph.phantoms.held_id(slot) {
            let seq = fresh(ph.phantoms.next_instance());
            p.body
                .held
                .insert(item.location, HeldShown { id, item, seq });
        }
    }
}

/// The stand-in id of a phantom's character; none while its world has brought all the new names it
/// may ([`NEW_NAMES`]), or once every id is given: it is tried again a little later.
fn name(w: &mut World, t: f64, p: &mut Phantom) -> Option<ObjectId> {
    if t < p.name_again_at {
        return None;
    }
    let new = w.federation.store.stand_ins.get(&p.who).is_none();
    let names = &mut w.federation.phase.names;
    let room = !new
        || names
            .entry(p.who.world().to_owned())
            .or_insert_with(|| Bucket::new(NEW_NAMES, t))
            .take(t);
    let id = room.then(|| stand_in_shown(w, &p.who)).flatten();
    if id.is_none() {
        p.name_again_at = t + NAME_AGAIN_SECS;
        let ph = &mut w.federation.phase;
        // With every id given, the log has said so already.
        if !room && t >= ph.names_log_at {
            ph.names_log_at = t + NAME_LOG_SECS;
            log::warn!(
                "Dereth Network: {} brings more new names than this world takes in an hour; some of its players are not shown yet",
                p.who.world()
            );
        }
    }
    id.map(ObjectId)
}

/// A phantom goes from the client of `character`; one nobody holds any more keeps no body.
fn hide(w: &mut World, slot: usize, p: &mut Phantom, character: u32) {
    if let Some(s) = w.federation.phase.seen.get_mut(&character) {
        s.holds.retain(|h| h.slot != slot);
    }
    let viewers = &mut p.body.viewers;
    let Some(i) = viewers.iter().position(|v| v.character == character) else {
        return;
    };
    let v = viewers.swap_remove(i);
    for m in wire::deletes(p) {
        enqueue_send(w, v.session, m);
    }
    undress(w, p);
}

/// A phantom goes from every client that holds it.
pub(super) fn hide_all(w: &mut World, slot: usize, p: &mut Phantom) {
    let viewers: Vec<u32> = p.body.viewers.iter().map(|v| v.character).collect();
    for c in viewers {
        hide(w, slot, p, c);
    }
}

/// A phantom nobody holds is no object any more.
fn undress(w: &mut World, p: &mut Phantom) {
    if p.body.viewers.is_empty() {
        let body = std::mem::take(&mut p.body);
        w.federation.phase.phantoms.unname(&body);
    }
}

/// A phantom goes from every client and is forgotten.
pub(super) fn remove(w: &mut World, slot: usize) {
    with(w, slot, |w, p| hide_all(w, slot, p));
    w.federation.phase.phantoms.forget(slot);
}

/// A character left the world: what its client held went with it.
pub(super) fn forget(w: &mut World, character: u32) {
    let Some(s) = w.federation.phase.seen.remove(&character) else {
        return;
    };
    for hold in s.holds {
        with(w, hold.slot, |w, p| {
            p.body.viewers.retain(|v| v.character != character);
            undress(w, p);
        });
    }
}

/// Whether `character`'s player's client holds the phantom in `slot`.
pub(super) fn holds(w: &World, character: u32, slot: usize) -> bool {
    let seen = w.federation.phase.seen.get(&character);
    seen.is_some_and(|s| s.slots().any(|held| held == slot))
}

/// The character of the phantom `id` names (its own id, or that of an item it holds), when
/// `character`'s client holds it: what a request by that id names, whatever the stand-in table says
/// of the id now.
pub(super) fn held_character(
    w: &World,
    character: u32,
    id: u32,
) -> Option<dereth_network_protocol::Address> {
    let slot = w.federation.phase.phantoms.named(id)?;
    holds(w, character, slot).then_some(())?;
    w.federation.phase.phantoms.get(slot).map(|p| p.who.clone())
}

/// `player`'s client asked for the object `id` again, as a client does for one it lacks (it asks
/// again every 20 seconds while it does): a phantom it holds, or what one holds, is created for it
/// alone where it stands by now, with what it holds, and no delete first, since a client parks a
/// delete for an object it lacks and would take the create away with it; at most once every
/// [`RESEND_SECS`] for one phantom. False when its client holds none of that id.
pub(super) fn describe_again(w: &mut World, t: f64, player: ObjectGuid, id: u32) -> bool {
    let character = player.full();
    let Some(slot) = w.federation.phase.phantoms.named(id) else {
        return false;
    };
    let Some(s) = w.federation.phase.seen.get_mut(&character) else {
        return false;
    };
    if !s.holds.iter().any(|h| h.slot == slot) {
        return false;
    }
    let held: BTreeSet<usize> = s.holds.iter().map(|h| h.slot).collect();
    s.resent.retain(|slot, _| held.contains(slot));
    if s.resent.get(&slot).is_some_and(|&at| t - at < RESEND_SECS) {
        return true;
    }
    s.resent.insert(slot, t);
    let Some((mover, _)) = stands(w, player) else {
        return true;
    };
    with(w, slot, |w, p| {
        let Some(spot) = spot_of(w, t, p, mover) else {
            return;
        };
        let at = aimed(w, t, p, spot, mover);
        let Some(v) = p.body.viewers.iter_mut().find(|v| v.character == character) else {
            return;
        };
        (v.far, v.unplayed) = (false, false);
        let session = v.session;
        for m in wire::creates(p, &Pen::of(w), &at.at) {
            enqueue_send(w, session, m);
        }
    });
    true
}

/// Whether `character`'s client was shown the phantom of stand-in id `id` since its player came
/// into the world ([`MOST_SHOWN_KEPT`] of them at most), or holds it now.
pub(super) fn was_shown(w: &World, character: u32, id: u32) -> bool {
    let Some(s) = w.federation.phase.seen.get(&character) else {
        return false;
    };
    let holds = || {
        let slot = w.federation.phase.phantoms.named(id);
        slot.is_some_and(|slot| s.slots().any(|held| held == slot))
    };
    s.shown.contains(&id) || holds()
}

/// `character`'s player selected `id`: a phantom its client holds, or none (0).
pub(super) fn selects(w: &mut World, character: u32, id: u32) {
    if let Some(s) = w.federation.phase.seen.get_mut(&character) {
        s.selected = id;
    }
}

/// Whether `p` is what `character`'s player selected last.
pub(super) fn has_selected(w: &World, character: u32, p: &Phantom) -> bool {
    let seen = w.federation.phase.seen.get(&character);
    seen.is_some_and(|s| s.selected(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Divergence: V-phasing
    ///
    /// Of more blocks than the hub takes, those this world's players stand in are kept before any
    /// around them; of fewer, all are.
    #[test]
    fn a_crowded_view_keeps_the_blocks_players_stand_in() {
        let around: BTreeSet<u16> = (1..=9).collect();
        let own = BTreeSet::from([5, 9]);
        assert_eq!(
            most_of(&own, around.clone(), 9),
            [1, 2, 3, 4, 5, 6, 7, 8, 9]
        );
        assert_eq!(most_of(&own, around.clone(), 4), [1, 2, 5, 9]);
        assert_eq!(most_of(&own, around, 1), [5]);
    }
}
