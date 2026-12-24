//! Divergence: V-phasing
//! Phasing: on worlds whose operators turn it on, a phased character is shown in the other world
//! where it stands, as a phantom its players' clients take for a player: created under its
//! stand-in id and address, ethereal, falling and held at edges as any player is, not attackable
//! and never a player-killer, with the operator's radar color and translucency, moved as its
//! states come, and deleted when it goes, leaves the view, its world or the link goes, or nothing
//! is heard of it for a minute. `@dn phase` turns a character out of seeing and being seen, as
//! being off the network does; appearing offline hides it while it still sees; a squelch hides a
//! phantom from the squelcher, and an operator's block of a whole world keeps both worlds apart. A
//! phantom stands outdoors at its own height where this world has something there to stand on, else
//! on this world's ground, and is hidden where that spot is in a building's room here; indoors only
//! in a cell this world has; nothing touches it. A character's state goes at once when its motion
//! changes (a cast's gesture too), at most five a second, at the place its client gave; a jump
//! leaves from where its client says and lands where its client next stands. A phantom's new place
//! is measured from where its motion carried it: a late one never pulls it back, one after a stop
//! slides it, one a few steps ahead of it standing still walks it there, arriving within 0.3 m and
//! ended by its motion when its time is up, and one farther puts it there at once. A player in a
//! combat stance, and a player-killer, sees phantoms and is seen as any player is.
//! Fixture: two virtual-time worlds through the hub's in-process routing (`super::Net`), or one
//! world handed the hub's phase frames directly; on flat land, or on the retail files' land.

use std::sync::Arc;

use dereth_network_protocol::phase::{
    Details, Face, Held, HeldItem, Look, Motion, PhaseMessage, PhaseState, Speech, TextureChange,
};
use dereth_network_protocol::standin::{is_held, is_stand_in};
use dereth_network_protocol::Address;
use dereth_primitives::{num::math, CellId, ObjectId};
use dereth_protocol::movement::{
    AutonomousPosition, MoveTimestamps, MoveToStatePack, MovementAutonomousPosition,
    MovementMoveToState, MovementPositionEvent, MovementSetObjectMovement, RawMotionState,
};
use dereth_protocol::objects::{
    ItemCreateObject, ItemDeleteObject, ItemObjDescEvent, ItemParentEvent, ObjectCreatePayload,
};
use dereth_protocol::types::physicsdesc::flags as physics;
use dereth_protocol::types::{Frame, PositionWire, Quat, Vec3};
use empyrean_entity::enums::PropertyDataId;
use empyrean_entity::ObjectGuid;
use empyrean_testkit::land;
use empyrean_world::federation::{self, phase};
use empyrean_world::physics::phys_ext;
use empyrean_world::world_objects::{player_character, player_location};

use super::{seed, Net, Seed, HOME, OTHER_MOTION_TABLE, OTHER_SETUP};

mod bounds;
mod changes;
mod sent;
mod sight;
mod taking_part;
mod told;

const ETHEREAL: u32 = 0x4;
const IGNORE_COLLISIONS: u32 = 0x10;
const GRAVITY: u32 = 0x400;
/// A body held at an edge deeper than a step, along which it slides.
const EDGE_SLIDE: u32 = 0x40_0000;
const PLAYER: u32 = 0x8;
const ATTACKABLE: u32 = 0x10;
/// A player-killer's, a free player-killer's and a player-killer lite's marks.
const PLAYER_KILLER_BITS: u32 = 0x20 | 0x20_0000 | 0x200_0000;
const UPDATE_HEALTH: u32 = 0x01C0;
const USE_DONE: u32 = 0x01C7;
const ATTACK_DONE: u32 = 0x01A7;
/// The error an attack ends with when it ends without a blow (`ActionCancelled`).
const ACTION_CANCELLED: u32 = 0x36;
const SAVE_FAILED: u32 = 0x00A0;
const APPRAISAL: u32 = 0x00C9;
/// An object hidden from the interface: in no list, and a click passes through it.
const UI_HIDDEN: u32 = 0x80;
/// An object that cannot be picked up.
const STUCK: u32 = 0x04;

fn ann() -> Seed {
    seed("ann", 0x5000_0001, "Ann")
}

fn bob() -> Seed {
    seed("bob", 0x5000_0001, "Bob")
}

/// What `@dn phase` and `@dn phase on` say while the character sees and is seen.
const PHASED: &str = "You see and hear players of other worlds who stand where you stand, and they see and hear you. Type @dn phase off to stop.";

/// Gives a character a motion table, which every player has and its look names.
fn drawn(net: &mut Net, slug: &str, s: Seed) {
    let w = &mut net.world(slug).ts.world;
    if let Some(o) = w.objects.get_mut(ObjectGuid::new(s.guid)) {
        o.set_property(PropertyDataId::MotionTable, 0x0900_0001);
    }
}

/// Whether `slug`'s world moves its players itself between their clients' reports, as a world does
/// unless its operator turns that off.
fn moves_its_players(net: &mut Net, slug: &str, moves: bool) {
    use empyrean_world::managers::property_manager::modify_bool;
    use empyrean_world::world_objects::player_tick::refresh_movement_options;
    let w = &mut net.world(slug).ts.world;
    assert!(modify_bool(w, "player_server_movement", moves));
    refresh_movement_options(w);
}

/// Turns phasing on for `slug`'s world, with `settings` beside it.
fn phasing(net: &mut Net, slug: &str, settings: impl FnOnce(&mut phase::PhasingSettings)) {
    let w = &mut net.world(slug).ts.world;
    let p = &mut w.federation.settings.phasing;
    p.on = true;
    settings(p);
}

/// Ann on aa and Bob on bb, both on the network and standing at the same place of their worlds,
/// both worlds phasing; each world's player is shown the other world's.
fn phased() -> Net {
    let mut net = super::two_worlds(false);
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    phasing(&mut net, "aa", |_| {});
    phasing(&mut net, "bb", |_| {});
    net.advance(3.0);
    net
}

/// The client messages of type `M` `who` received since `mark` (a length of its inbox).
fn got<M: dereth_protocol::Message>(net: &mut Net, slug: &str, who: &str, mark: usize) -> Vec<M> {
    let w = net.world(slug);
    w.ts.received_raw(w.clients[who])[mark..]
        .iter()
        .filter(|m| m.opcode == M::OPCODE.0)
        .map(|m| dereth_protocol::read_body_padded::<M>(&m.body).expect("a message decodes"))
        .collect()
}

/// The game events of `kind` `who` received since `mark`, as their bodies.
fn events(net: &mut Net, slug: &str, who: &str, mark: usize, kind: u32) -> Vec<Vec<u8>> {
    let w = net.world(slug);
    w.ts.received_raw(w.clients[who])[mark..]
        .iter()
        .filter(|m| {
            m.opcode == super::GAME_EVENT
                && u32::from_le_bytes(m.body[8..12].try_into().expect("an event header")) == kind
        })
        .map(|m| m.body[12..].to_vec())
        .collect()
}

/// The phantoms `who`'s client was created since `mark`.
fn created(net: &mut Net, slug: &str, who: &str, mark: usize) -> Vec<ObjectCreatePayload> {
    got::<ItemCreateObject>(net, slug, who, mark)
        .into_iter()
        .map(|c| c.0)
        .filter(|c| is_stand_in(c.id.0))
        .collect()
}

/// The phantoms `who`'s client was told were deleted since `mark`.
fn deleted(net: &mut Net, slug: &str, who: &str, mark: usize) -> Vec<u32> {
    got::<ItemDeleteObject>(net, slug, who, mark)
        .into_iter()
        .map(|d| d.id.0)
        .filter(|id| is_stand_in(*id))
        .collect()
}

/// The stand-in id the phantom of `name` is held under by the client of `slug`'s player (every
/// character of these worlds has the same id).
fn phantom_of(net: &mut Net, slug: &str, name: &str) -> Option<u32> {
    let c = ann().guid;
    let w = &net.world(slug).ts.world;
    let ids = w.federation.phase.shown_to(c);
    ids.into_iter().find(|id| {
        w.federation
            .store
            .stand_ins
            .who(*id)
            .is_some_and(|a| a.to_string() == name)
    })
}

/// `who` moves to `(x, y)` of its block, as its client reports where it stands.
fn walk_to(net: &mut Net, slug: &str, who: &str, x: f32, y: f32) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cell = u32::from(HOME) << 16 | ((x / 24.0) as u32 * 8 + (y / 24.0) as u32 + 1);
    let w = net.world(slug);
    let id = w.clients[who];
    w.ts.send_game_action(
        id,
        &MovementAutonomousPosition(AutonomousPosition {
            position: PositionWire {
                objcell_id: cell,
                frame: Frame {
                    origin: Vec3 { x, y, z: 20.0 },
                    orientation: Quat {
                        w: 1.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                },
            },
            timestamps: MoveTimestamps::default(),
            contact: 1,
        }),
    );
    net.advance(1.5);
}

/// Divergence: V-phasing
///
/// A phased character's view, look and state reach the other world, whose player is sent a
/// player's create for it: under its stand-in id, named by its address, ethereal and not
/// attackable, its radar blip green, solid, standing on that world's ground; the plain look where
/// that world's files lack its own. Its small moves follow as position updates, on the ground.
/// Both worlds see each other.
#[test]
fn a_phased_character_is_shown_in_the_other_world_where_it_stands_and_moves_there() {
    let mut net = super::two_worlds(false);
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    let mb = net.mark("bb", "Bob");
    let ma = net.mark("aa", "Ann");
    phasing(&mut net, "aa", |_| {});
    phasing(&mut net, "bb", |_| {});
    net.advance(3.0);

    let views: Vec<&PhaseMessage> = net
        .phase_sent
        .iter()
        .filter(|(s, m)| s == "aa" && matches!(m, PhaseMessage::View { .. }))
        .map(|(_, m)| m)
        .collect();
    let Some(PhaseMessage::View {
        blocks, blocked, ..
    }) = views.first()
    else {
        panic!("aa sends its view: {:?}", net.phase_sent);
    };
    let mut around =
        dereth_network_protocol::phase::blocks_in_sight(u32::from(HOME) << 16 | 1, true);
    around.sort_unstable();
    assert_eq!(blocks, &around, "the blocks around Ann");
    assert!(blocked.is_empty());
    assert!(
        net.phase_sent.iter().any(|(s, m)| s == "aa"
            && matches!(m, PhaseMessage::Look { looks } if looks[0].who.to_string() == "Ann@aa")),
        "Ann's look goes to the hub"
    );

    let shown = created(&mut net, "bb", "Bob", mb);
    assert_eq!(shown.len(), 1, "{shown:?}");
    let c = &shown[0];
    assert_eq!(c.wdesc.name, "Ann@aa");
    assert_eq!(c.wdesc.blip_color, Some(7), "green on the radar");
    assert_eq!(c.wdesc.radar_enum, Some(4), "always on the radar");
    assert_eq!(c.wdesc.useability, Some(1), "not usable");
    assert_eq!(c.wdesc.bitfield & (PLAYER | ATTACKABLE), PLAYER);
    assert_eq!(
        c.wdesc.bitfield & PLAYER_KILLER_BITS,
        0,
        "never a player-killer"
    );
    assert_eq!(
        c.physicsdesc.state & (ETHEREAL | IGNORE_COLLISIONS),
        ETHEREAL | IGNORE_COLLISIONS,
        "nothing collides with it"
    );
    assert_eq!(
        c.physicsdesc.state & (GRAVITY | EDGE_SLIDE),
        GRAVITY | EDGE_SLIDE,
        "it falls, and is held at an edge, as any player"
    );
    assert!(
        phantom_messages(&mut net, c.id.0, mb).is_empty(),
        "and needs nothing more"
    );
    assert_eq!(c.physicsdesc.translucency, None, "solid");
    assert_eq!(c.physicsdesc.bitfield & physics::TRANSLUCENCY, 0);
    assert_eq!(
        c.physicsdesc.setup_id,
        Some(phase::PLAIN_SETUP),
        "bb's files lack Ann's setup: the plain look"
    );
    let at = c.physicsdesc.position.expect("where it stands");
    assert_eq!(at.objcell_id >> 16, u32::from(HOME));
    assert_eq!(
        (at.frame.origin.x, at.frame.origin.y, at.frame.origin.z),
        (60.0, 100.0, 20.0)
    );
    let id = c.id.0;
    assert_eq!(
        net.world("bb")
            .ts
            .world
            .federation
            .store
            .stand_ins
            .who(id)
            .map(ToString::to_string),
        Some("Ann@aa".to_owned()),
        "its stand-in id"
    );
    assert_eq!(
        created(&mut net, "aa", "Ann", ma)
            .iter()
            .map(|c| c.wdesc.name.clone())
            .collect::<Vec<_>>(),
        ["Bob@bb"],
        "and Ann sees Bob"
    );

    let mb = net.mark("bb", "Bob");
    walk_to(&mut net, "aa", "Ann", 60.8, 100.0);
    let moved: Vec<MovementPositionEvent> = got::<MovementPositionEvent>(&mut net, "bb", "Bob", mb)
        .into_iter()
        .filter(|p| p.id.0 == id)
        .collect();
    let last = moved.last().expect("Ann's move reaches Bob");
    assert_eq!(last.position.origin.origin.x, 60.8);
    assert!(last.position.has_contact(), "on the ground");
    assert!(
        created(&mut net, "bb", "Bob", mb).is_empty(),
        "a move is no new object"
    );
}

/// Divergence: V-phasing
///
/// A phantom goes from the clients that hold it when its character logs out, and the hub hears
/// it is gone.
#[test]
fn a_phantom_goes_when_its_character_logs_out() {
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let mb = net.mark("bb", "Bob");
    let mark = net.phase_sent.len();
    let w = net.world("aa");
    let c = w.clients["Ann"];
    w.ts.client_mut(c).log_off();
    net.advance(12.0);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);
    assert!(
        net.phase_sent[mark..].iter().any(|(s, m)| s == "aa"
            && matches!(m, PhaseMessage::Gone { who } if who[0].to_string() == "Ann@aa")),
        "{:?}",
        &net.phase_sent[mark..]
    );
}

/// Divergence: V-phasing
///
/// `@dn phase off` takes a character out of seeing and of being seen, both at once; `@dn phase`
/// says where it stands; `@dn phase on` puts it back. The choice survives `@dn off` and `@dn on`,
/// and `@dn on` on a world that phases says so only of a phased character.
#[test]
fn dn_phase_off_takes_a_character_out_of_seeing_and_being_seen() {
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let bobs = phantom_of(&mut net, "aa", "Bob@bb").expect("Ann sees Bob");
    let m = net.mark("bb", "Bob");
    net.say("bb", "Bob", "@dn phase");
    assert_eq!(Net::lines(&net.since("bb", "Bob", m)), [PHASED]);

    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    net.say("bb", "Bob", "@dn phase off");
    net.advance(2.0);
    assert_eq!(
        Net::lines(&net.since("bb", "Bob", mb)),
        ["You no longer see or hear players of other worlds, and they no longer see or hear you."]
    );
    assert_eq!(
        deleted(&mut net, "bb", "Bob", mb),
        [anns],
        "Bob sees nobody"
    );
    assert_eq!(
        deleted(&mut net, "aa", "Ann", ma),
        [bobs],
        "and nobody sees Bob"
    );
    net.advance(5.0);
    assert!(created(&mut net, "bb", "Bob", mb).is_empty());
    assert!(created(&mut net, "aa", "Ann", ma).is_empty());

    let m = net.mark("bb", "Bob");
    net.say("bb", "Bob", "@dn phase");
    assert_eq!(
        Net::lines(&net.since("bb", "Bob", m)),
        ["You don't see or hear players of other worlds, and they don't see or hear you. Type @dn phase on to start."]
    );
    // Off the network and back on, it stays out, and is not told it is seen.
    net.say("bb", "Bob", "@dn off");
    let m = net.mark("bb", "Bob");
    net.say("bb", "Bob", "@dn on");
    let lines = Net::lines(&net.since("bb", "Bob", m));
    assert!(
        !lines.iter().any(|l| l == federation::commands::PHASED_ON),
        "{lines:?}"
    );
    net.advance(3.0);
    assert!(phantom_of(&mut net, "bb", "Ann@aa").is_none());

    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    net.say("bb", "Bob", "@dn phase on");
    net.advance(3.0);
    assert_eq!(Net::lines(&net.since("bb", "Bob", mb)), [PHASED]);
    assert_eq!(
        created(&mut net, "bb", "Bob", mb).len(),
        1,
        "Bob sees Ann again"
    );
    assert_eq!(
        created(&mut net, "aa", "Ann", ma).len(),
        1,
        "and Ann sees Bob"
    );
}

/// Divergence: V-phasing
///
/// A character off the network is never phased: `@dn off` takes it out of both, `@dn phase on` is
/// taken there too and says what is still to do, and `@dn on` on a world that phases tells it it
/// is seen.
#[test]
fn a_character_off_the_network_neither_sees_nor_is_seen() {
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let bobs = phantom_of(&mut net, "aa", "Bob@bb").expect("Ann sees Bob");
    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    net.say("bb", "Bob", "@dn off");
    net.advance(2.0);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [anns]);
    assert_eq!(deleted(&mut net, "aa", "Ann", ma), [bobs]);
    let m = net.mark("bb", "Bob");
    net.say("bb", "Bob", "@dn phase on");
    assert_eq!(
        Net::lines(&net.since("bb", "Bob", m)),
        ["Type @dn on to join the Dereth Network. Then you will see and hear players of other worlds who stand where you stand, and they you."]
    );
    let m = net.mark("bb", "Bob");
    net.say("bb", "Bob", "@dn on");
    let lines = Net::lines(&net.since("bb", "Bob", m));
    assert!(
        lines.iter().any(|l| l == federation::commands::PHASED_ON),
        "{lines:?}"
    );
    net.advance(3.0);
    assert!(phantom_of(&mut net, "bb", "Ann@aa").is_some());
}

/// Divergence: V-phasing
///
/// On a world that does not phase, `@dn phase` says so and its help names no phasing command, but a
/// player's choice is taken and kept for when it does; a world that phases lists the commands.
#[test]
fn a_world_that_does_not_phase_says_so_and_keeps_a_players_choice() {
    let mut net = super::two_worlds(false);
    let m = net.mark("aa", "Ann");
    net.say("aa", "Ann", "@dn phase");
    net.say("aa", "Ann", "@dn phase off");
    net.say("aa", "Ann", "@dn help");
    let lines = Net::lines(&net.since("aa", "Ann", m));
    assert_eq!(
        lines[..2],
        [
            "This world doesn't show players of other worlds now. When it does, you will see and hear those who stand where you stand, and they you.",
            "You no longer see or hear players of other worlds, and they no longer see or hear you."
        ]
    );
    assert!(!lines[2].contains("@dn phase"), "{lines:?}");
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    phasing(&mut net, "aa", |_| {});
    phasing(&mut net, "bb", |_| {});
    let m = net.mark("aa", "Ann");
    net.advance(3.0);
    assert!(
        created(&mut net, "aa", "Ann", m).is_empty(),
        "she sees none"
    );
    assert!(
        phantom_of(&mut net, "bb", "Ann@aa").is_none(),
        "nor is seen"
    );
    let m = net.mark("aa", "Ann");
    net.say("aa", "Ann", "@dn help");
    let lines = Net::lines(&net.since("aa", "Ann", m));
    assert!(
        lines[0].contains("@dn phase off - stop seeing and hearing players of other worlds"),
        "{lines:?}"
    );
}

/// Divergence: V-phasing
///
/// A character appearing offline is not seen in the other world, and still sees its players.
#[test]
fn a_character_appearing_offline_sees_and_is_not_seen() {
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    let w = &mut net.world("aa").ts.world;
    let g = ObjectGuid::new(ann().guid);
    player_character::set_appear_offline(w, g, true);
    net.advance(2.0);
    assert_eq!(
        deleted(&mut net, "bb", "Bob", mb),
        [anns],
        "Ann is not seen"
    );
    assert!(
        deleted(&mut net, "aa", "Ann", ma).is_empty(),
        "Ann still sees Bob"
    );
    assert!(phantom_of(&mut net, "aa", "Bob@bb").is_some());
}

/// Divergence: V-phasing
///
/// A squelch of a whole world hides its phantoms from the squelcher alone.
#[test]
fn a_squelch_hides_a_phantom_from_the_squelcher_alone() {
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    net.say("bb", "Bob", "@dn squelch aa");
    net.advance(2.0);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [anns]);
    assert!(
        deleted(&mut net, "aa", "Ann", ma).is_empty(),
        "Ann still sees Bob"
    );
    net.say("bb", "Bob", "@dn unsquelch aa");
    net.advance(2.0);
    assert!(phantom_of(&mut net, "bb", "Ann@aa").is_some());
}

/// Divergence: V-phasing
///
/// An operator's block of a whole world keeps the two worlds apart both ways: its view names the
/// world, and the hub hands neither the other's characters.
#[test]
fn a_block_of_a_whole_world_keeps_both_worlds_apart() {
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let bobs = phantom_of(&mut net, "aa", "Bob@bb").expect("Ann sees Bob");
    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    let mark = net.phase_sent.len();
    federation::commands::admin(
        &mut net.world("bb").ts.world,
        &["block".into(), "aa".into()],
    );
    net.advance(3.0);
    assert!(
        net.phase_sent[mark..].iter().any(|(s, m)| s == "bb"
            && matches!(m, PhaseMessage::View { blocked, .. } if blocked == &["aa".to_owned()])),
        "{:?}",
        &net.phase_sent[mark..]
    );
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [anns]);
    assert_eq!(deleted(&mut net, "aa", "Ann", ma), [bobs]);
}

/// Divergence: V-phasing
///
/// The operator's translucency and radar color are what a phantom is created with.
#[test]
fn a_phantom_wears_the_operators_translucency_and_radar_color() {
    let mut net = super::two_worlds(false);
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    phasing(&mut net, "aa", |_| {});
    phasing(&mut net, "bb", |p| {
        p.translucency = 0.4;
        p.radar_color = 3;
    });
    let mb = net.mark("bb", "Bob");
    net.advance(3.0);
    let shown = created(&mut net, "bb", "Bob", mb);
    let c = shown.first().expect("Bob sees Ann");
    assert_eq!(c.physicsdesc.translucency, Some(0.4));
    assert_ne!(c.physicsdesc.bitfield & physics::TRANSLUCENCY, 0);
    assert_eq!(c.wdesc.blip_color, Some(3));
}

/// Divergence: V-phasing
///
/// Using a phantom is answered as a use of anything the world has no object for, besides the line: a
/// walk the world was making the player take, to what it used before, stops.
#[test]
fn using_a_phantom_stops_a_walk_under_way_as_using_nothing_does() {
    use empyrean_world::world_objects::player_move;
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let him = ObjectGuid::new(bob().guid);
    let walks =
        |net: &mut Net| player_move::fields(&net.world("bb").ts.world, him).move_to_chain_counter;
    let before = walks(&mut net);
    let w = net.world("bb");
    let c = w.clients["Bob"];
    w.ts.send_game_action(
        c,
        &dereth_protocol::items::InventoryUseEvent {
            object: ObjectId(id),
        },
    );
    net.advance(0.3);
    assert_ne!(walks(&mut net), before, "the walk under way stops");
}

/// Divergence: V-phasing
///
/// Nothing touches a phantom: using it, using something on it, giving it something, casting at it,
/// attacking it, trading with it, recruiting it and swearing to it are each answered with the line
/// and what lets the client go on (an attack, melee or missile, ends as the world ends any:
/// `Combat_AttackDone` with `ActionCancelled`, which stops the client repeating it), and selecting
/// it is answered as a player at full health.
#[test]
fn a_request_naming_a_phantom_is_told_it_is_on_another_world() {
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let mb = net.mark("bb", "Bob");
    let w = net.world("bb");
    let c = w.clients["Bob"];
    w.ts.send_game_action(
        c,
        &dereth_protocol::items::InventoryUseEvent {
            object: ObjectId(id),
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::items::InventoryGiveObjectRequest {
            target: ObjectId(id),
            item: ObjectId(0x8000_0001),
            amount: 1,
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::combat::CombatTargetedMeleeAttack {
            target: ObjectId(id),
            attack_height: 2,
            power_level: 0.5,
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::combat::CombatTargetedMissileAttack {
            target: ObjectId(id),
            attack_height: 2,
            power_level: 0.5,
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::items::InventoryUseWithTargetEvent {
            object: ObjectId(0x8000_0001),
            target: ObjectId(id),
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::combat::MagicCastTargetedSpell {
            target: ObjectId(id),
            spell_id: 1,
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::trade::TradeOpenTradeNegotiations {
            partner: ObjectId(id),
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::social::FellowshipRecruit {
            target: ObjectId(id),
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::social::AllegianceSwearAllegiance {
            target: ObjectId(id),
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::combat::CombatQueryHealth {
            target: ObjectId(id),
        },
    );
    net.advance(0.5);
    assert_eq!(
        Net::lines(&net.since("bb", "Bob", mb)),
        [phase::ON_ANOTHER_WORLD; 9],
        "each but the selection"
    );
    assert_eq!(
        events(&mut net, "bb", "Bob", mb, ATTACK_DONE),
        [ACTION_CANCELLED.to_le_bytes(); 2],
        "each attack ends"
    );
    assert_eq!(
        events(&mut net, "bb", "Bob", mb, USE_DONE),
        [vec![0, 0, 0, 0], vec![0, 0, 0, 0], vec![0, 0, 0, 0]],
        "the use, the use of something on it and the cast each end"
    );
    assert_eq!(
        events(&mut net, "bb", "Bob", mb, SAVE_FAILED).len(),
        1,
        "the item given stays"
    );
    let health = events(&mut net, "bb", "Bob", mb, UPDATE_HEALTH);
    assert_eq!(health.len(), 1);
    assert_eq!(health[0][..4], id.to_le_bytes());
    assert_eq!(health[0][4..8], 1.0_f32.to_le_bytes(), "full health");

    // Anything else is the world's own to answer, a stand-in id that names no phantom among it.
    let mb = net.mark("bb", "Bob");
    let w = &mut net.world("bb").ts.world;
    let g = ObjectGuid::new(bob().guid);
    for other in [bob().guid, 0x8000_0001, id + 100] {
        phase::answered(w, g, other, |_| {});
        assert!(!phase::appraise(w, g, other), "{other:08X}");
        assert!(!phase::health(w, g, other), "{other:08X}");
    }
    net.advance(0.2);
    assert!(Net::lines(&net.since("bb", "Bob", mb)).is_empty());
}

/// Divergence: V-phasing
///
/// A world that goes offline takes its phantoms with it at once, and so does this world's own
/// link going.
#[test]
fn a_world_or_the_link_going_takes_the_phantoms_away() {
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let mb = net.mark("bb", "Bob");
    net.unlink("aa");
    assert_eq!(
        deleted(&mut net, "bb", "Bob", mb),
        [anns],
        "aa went offline"
    );

    net.link("aa");
    net.advance(3.0);
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann again");
    let mb = net.mark("bb", "Bob");
    net.unlink("bb");
    assert_eq!(
        deleted(&mut net, "bb", "Bob", mb),
        [anns],
        "bb's own link went"
    );
}

// ---- one world, handed the hub's frames ---------------------------------------------------------

/// Bob alone on bb, phasing, its land flat at HOME with [`rooms`], and its link up; `settings` beside
/// phasing.
fn alone(settings: impl FnOnce(&mut phase::PhasingSettings)) -> Net {
    alone_with(&[bob()], settings)
}

/// [`alone`], with `players` the world's characters (Bob first, the only one in the world).
fn alone_with(players: &[Seed], settings: impl FnOnce(&mut phase::PhasingSettings)) -> Net {
    alone_on(players, settings, |source| {
        source.add_flat_block(dereth_primitives::LandblockId(HOME), 10);
    })
}

/// The rooms of HOME: a hall seen from outside (`0x0150`), a chamber beside it that it sees
/// (`0x0152`), and a dungeon's closed room (`0x0170`).
fn rooms() -> [dereth_physics::EnvCellGeometry; 3] {
    [
        room(
            0x0150,
            [60.0, 100.0, 19.0],
            [90.0, 120.0, 40.0],
            true,
            &[0x0152],
        ),
        room(
            0x0152,
            [90.0, 100.0, 19.0],
            [110.0, 120.0, 40.0],
            true,
            &[0x0150],
        ),
        room(
            0x0170,
            [60.0, 130.0, -40.0],
            [90.0, 150.0, -10.0],
            false,
            &[],
        ),
    ]
}

/// A room of HOME that holds the points between `from` and `to` (meters in the block), seen from
/// `outside` or not, that sees the rooms `sees`.
fn room(
    cell: u32,
    from: [f32; 3],
    to: [f32; 3],
    outside: bool,
    sees: &[u32],
) -> dereth_physics::EnvCellGeometry {
    use dereth_physics::geom::{BspNode, BspNodeKind, BspTree, Sphere};
    let block = u32::from(HOME) << 16;
    let mut nodes = Vec::new();
    for axis in 0..3 {
        for (way, d) in [(1.0, -from[axis]), (-1.0, to[axis])] {
            let mut n = [0.0; 3];
            n[axis] = way;
            let next = u32::try_from(nodes.len() + 1).expect("six walls");
            nodes.push(BspNode {
                sphere: Sphere::default(),
                splitting_plane: dereth_physics::geom::Plane {
                    normal: dereth_primitives::Vec3::new(n[0], n[1], n[2]),
                    d,
                },
                pos_child: (next < 6).then_some(next),
                neg_child: None,
                kind: BspNodeKind::Node,
                in_polys: Vec::new(),
            });
        }
    }
    dereth_physics::EnvCellGeometry {
        id: CellId(block | cell),
        cell_bsp: Some(Arc::new(BspTree {
            nodes,
            polygons: Vec::new().into(),
        })),
        holds_without_portals: true,
        seen_outside: outside,
        stab_list: sees.iter().map(|c| CellId(block | c)).collect(),
        ..Default::default()
    }
}

/// [`alone_with`], on the land `land` makes of HOME.
fn alone_on(
    players: &[Seed],
    settings: impl FnOnce(&mut phase::PhasingSettings),
    land: impl FnOnce(&mut dereth_physics::StaticLandSource),
) -> Net {
    let mut source = dereth_physics::StaticLandSource::linear();
    land(&mut source);
    for r in rooms() {
        source.add_cell(r);
    }
    alone_over(players, settings, Arc::new(source))
}

/// [`alone_with`], its world made of `land`.
fn alone_over(
    players: &[Seed],
    settings: impl FnOnce(&mut phase::PhasingSettings),
    land: Arc<dyn dereth_physics::LandSource>,
) -> Net {
    let mut net = Net::new(&[("bb", players)]);
    {
        let w = &mut net.world("bb").ts.world;
        phys_ext::use_land_source(w, land);
        phys_ext::register_setup(w, land::TEST_SETUP, land::test_setup_geometry());
    }
    net.link("bb");
    net.enter("bb", bob());
    net.say("bb", "Bob", "@dn on");
    phasing(&mut net, "bb", settings);
    net.advance(1.0);
    net
}

fn zed(name: &str) -> Address {
    Address::parse(&format!("{name}@cc")).expect("an address")
}

fn look_of(who: &Address) -> Look {
    Look {
        who: who.clone(),
        setup: 0x0200_0004,
        motion_table: 0x0900_0001,
        sound_table: None,
        effect_table: None,
        palette: None,
        subpalettes: Vec::new(),
        textures: Vec::new(),
        parts: Vec::new(),
        scale: None,
    }
}

/// Another shape for the character of [`look_of`], which bb's files have too, at `scale`.
fn other_shape(who: &Address, scale: Option<f64>) -> Look {
    Look {
        setup: OTHER_SETUP,
        motion_table: OTHER_MOTION_TABLE,
        scale,
        ..look_of(who)
    }
}

fn state_of(who: &Address, cell: u32, x: f64, y: f64, z: f64) -> PhaseState {
    PhaseState {
        who: who.clone(),
        cell: u32::from(HOME) << 16 | cell,
        x,
        y,
        z,
        heading: 90.0,
        motion: Motion::standing(),
        grounded: true,
        actions: Vec::new(),
        effects: Vec::new(),
        sounds: Vec::new(),
        jump: None,
        age: 0.0,
    }
}

/// The hub hands bb `look`.
fn hand_look(net: &mut Net, look: Look) {
    net.hub_hands_phase("bb", &PhaseMessage::Look { looks: vec![look] });
}

/// The hub hands bb `who`'s look and state.
fn hand(net: &mut Net, who: &Address, state: PhaseState) {
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Look {
            looks: vec![look_of(who)],
        },
    );
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::State {
            states: vec![state],
        },
    );
    net.advance(0.5);
}

/// Divergence: V-phasing
///
/// Outdoors a phantom stands on this world's ground, whatever height its own world put it at;
/// indoors only in a cell this world has, at its own height, and it goes when it moves into one
/// this world lacks.
#[test]
fn a_phantom_stands_on_this_worlds_ground_and_only_in_cells_this_world_has() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 35.0));
    let shown = created(&mut net, "bb", "Bob", mb);
    let at = shown
        .first()
        .and_then(|c| c.physicsdesc.position)
        .expect("Zed is shown");
    assert_eq!(at.frame.origin.z, 20.0, "on bb's ground, not at 35");
    let id = shown[0].id.0;

    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::State {
            states: vec![state_of(&z, 0x0150, 70.0, 110.0, 31.5)],
        },
    );
    net.advance(0.5);
    let moved = got::<MovementPositionEvent>(&mut net, "bb", "Bob", mb);
    let last = moved.last().expect("Zed goes indoors");
    assert_eq!(last.position.origin.objcell_id & 0xFFFF, 0x0150);
    assert_eq!(
        last.position.origin.origin.z, 31.5,
        "indoors at its own height"
    );

    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::State {
            states: vec![state_of(&z, 0x0151, 70.0, 110.0, 31.5)],
        },
    );
    net.advance(0.5);
    assert_eq!(
        deleted(&mut net, "bb", "Bob", mb),
        [id],
        "bb has no cell 0x0151"
    );

    let other = zed("Yan");
    let mb = net.mark("bb", "Bob");
    hand(
        &mut net,
        &other,
        state_of(&other, 0x0160, 70.0, 110.0, 31.5),
    );
    assert!(
        created(&mut net, "bb", "Bob", mb).is_empty(),
        "a phantom first heard of in a cell bb lacks is never shown"
    );
}

/// Divergence: V-phasing
///
/// A phantom nothing has been heard of for a minute goes.
#[test]
fn a_phantom_unheard_of_for_a_minute_goes() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown");
    net.advance(55.0);
    assert!(deleted(&mut net, "bb", "Bob", mb).is_empty(), "not yet");
    net.advance(10.0);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);
}

/// Divergence: V-phasing
///
/// A player is shown at most the operator's number of phantoms, the nearest first; a farther one
/// comes when a nearer one goes.
#[test]
fn a_player_is_shown_the_nearest_phantoms_up_to_the_operators_number() {
    let mut net = alone(|p| p.most = 1);
    let (near, far) = (zed("Near"), zed("Far"));
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &far, state_of(&far, 0x001D, 90.0, 110.0, 20.0));
    hand(&mut net, &near, state_of(&near, 0x001D, 65.0, 105.0, 20.0));
    let shown: Vec<String> = created(&mut net, "bb", "Bob", mb)
        .into_iter()
        .map(|c| c.wdesc.name)
        .collect();
    assert_eq!(
        shown,
        ["Far@cc", "Near@cc"],
        "Far first, then Near in its place"
    );
    let deleted_far = deleted(&mut net, "bb", "Bob", mb);
    assert_eq!(deleted_far.len(), 1, "Far made way for the nearer");

    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase("bb", &PhaseMessage::Gone { who: vec![near] });
    net.advance(0.5);
    let shown: Vec<String> = created(&mut net, "bb", "Bob", mb)
        .into_iter()
        .map(|c| c.wdesc.name)
        .collect();
    assert_eq!(shown, ["Far@cc"]);
}

/// Divergence: V-phasing
///
/// A character standing in a block the operator keeps out of phasing neither sees nor is seen:
/// the view leaves the block out.
#[test]
fn a_block_kept_out_of_phasing_neither_sees_nor_is_seen() {
    const NEXT: u16 = HOME + 0x0100;
    let mut net = alone_on(
        &[bob(), cy()],
        |p| {
            p.off_blocks.insert(HOME);
        },
        |source| {
            for block in [HOME, NEXT] {
                source.add_flat_block(dereth_primitives::LandblockId(block), 10);
            }
        },
    );
    drawn(&mut net, "bb", bob());
    let views = |net: &Net| -> Vec<Vec<u16>> {
        let sent = net.phase_sent.iter();
        sent.filter_map(|(_, m)| match m {
            PhaseMessage::View { blocks, .. } => Some(blocks.clone()),
            _ => None,
        })
        .collect()
    };
    assert_eq!(
        views(&net),
        [Vec::<u16>::new()],
        "Bob, who stands in it, sees nowhere"
    );
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Watched {
            blocks: vec![HOME, NEXT],
            worlds: vec!["cc".into()],
        },
    );
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    net.advance(2.0);
    assert!(created(&mut net, "bb", "Bob", mb).is_empty());
    assert!(
        states_sent(&net, "bb", "Bob@bb", 0).is_empty(),
        "nor is Bob told of, though the hub says the block is watched"
    );

    // Cy, in the next block, sees around it, but not into the one kept out, and is seen.
    net.enter("bb", cy());
    drawn(&mut net, "bb", cy());
    net.say("bb", "Cy", "@dn on");
    let there = empyrean_entity::Position::from_components(
        u32::from(NEXT) << 16 | 0x0005,
        10.0,
        100.0,
        20.0,
        0.0,
        0.0,
        0.0,
        1.0,
        false,
    );
    let g = ObjectGuid::new(cy().guid);
    let w = &mut net.world("bb").ts.world;
    player_location::teleport(w, g, &there, false);
    player_location::on_teleport_complete(w, g);
    net.advance(3.0);
    let seen = views(&net).pop().expect("a view");
    assert!(
        seen.contains(&NEXT) && !seen.contains(&HOME) && seen.len() == 8,
        "{seen:04X?}"
    );
    assert!(!states_sent(&net, "bb", "Cy@bb", 0).is_empty());
    assert!(created(&mut net, "bb", "Cy", 0).is_empty(), "not Zed");
}

/// Divergence: V-phasing
///
/// A one-shot motion a phantom's character began reaches the clients that hold it with its
/// motion.
#[test]
fn a_phantoms_one_shot_motion_reaches_the_client() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown");
    let mut waving = state_of(&z, 0x001D, 70.0, 110.0, 20.0);
    waving.actions = vec![dereth_network_protocol::phase::Action {
        command: empyrean_entity::enums::MotionCommand::Wave.0,
        speed: None,
    }];
    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::State {
            states: vec![waving],
        },
    );
    net.advance(0.3);
    let motions: Vec<MovementSetObjectMovement> = got(&mut net, "bb", "Bob", mb);
    let m = motions.iter().find(|m| m.id.0 == id).expect("its motion");
    let b = m.decoded_movement().expect("a movement");
    let st = b.body.interpreted.expect("its state");
    assert_eq!(st.actions.len(), 1, "the wave");
    assert_eq!(
        u32::from(st.actions[0].command_index),
        empyrean_entity::enums::MotionCommand::Wave.0 & 0xFFFF,
        "in this world's numbering, the final one's"
    );
}

/// Divergence: V-phasing
///
/// A phantom whose look changes in more than its description (here its setup and its scale) is
/// deleted and created again on the clients that hold it, under the same id, as when first shown.
#[test]
fn a_phantom_whose_shape_changes_is_created_again() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown");
    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Look {
            looks: vec![other_shape(&z, Some(1.5))],
        },
    );
    net.advance(0.3);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);
    let again = created(&mut net, "bb", "Bob", mb);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].id.0, id);
    assert_eq!(again[0].physicsdesc.setup_id, Some(OTHER_SETUP));
    assert_eq!(again[0].physicsdesc.object_scale, Some(1.5));
    assert_eq!(
        opcodes_and_falls(&as_shown(&mut net, id, mb)),
        [(0xF747, None), (0xF745, Some(true))]
    );
}

/// Divergence: V-phasing
///
/// A character whose shape keeps changing is created again at most once in five seconds, in the
/// shape it has by then, however often its world says another: a client is never made to delete and
/// create without end.
/// Spec: world behavior: what a phantom looks like: created afresh at most every five seconds.
#[test]
fn a_phantom_whose_shape_keeps_changing_is_created_at_most_every_five_seconds() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    let mb = net.mark("bb", "Bob");
    // Ten looks a second for twenty seconds, none like the one before it.
    for i in 0..200 {
        let look = if i % 2 == 0 {
            other_shape(&z, Some(1.0 + f64::from(i) / 1000.0))
        } else {
            look_of(&z)
        };
        net.hub_hands_phase("bb", &PhaseMessage::Look { looks: vec![look] });
        net.advance(0.1);
    }
    let made = created(&mut net, "bb", "Bob", mb).len();
    assert!((4..=5).contains(&made), "created {made} times in 20 s");
    assert_eq!(deleted(&mut net, "bb", "Bob", mb).len(), made);
    // It ends in the last shape its world said.
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Look {
            looks: vec![other_shape(&z, Some(1.25))],
        },
    );
    net.advance(6.0);
    let last = created(&mut net, "bb", "Bob", mb);
    let last = &last.last().expect("its last shape").physicsdesc;
    assert_eq!(
        (last.setup_id, last.object_scale),
        (Some(OTHER_SETUP), Some(1.25))
    );
}

// ---- standing on what this world has ------------------------------------------------------------

/// A static rock in bb's land: one sphere of `radius` centered at `at` (meters in the block).
fn rock(net: &mut Net, at: dereth_primitives::Vec3, radius: f32) {
    use dereth_physics::geom::Sphere;
    use dereth_primitives::{Frame, Position, Quat};
    let w = &mut net.world("bb").ts.world;
    let geometry = Arc::new(dereth_physics::SetupGeometry {
        spheres: vec![Sphere::new(dereth_primitives::Vec3::ZERO, radius)],
        sorting_sphere: Sphere::new(dereth_primitives::Vec3::ZERO, radius),
        radius,
        height: radius * 2.0,
        ..dereth_physics::SetupGeometry::default()
    });
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let c = CellId(u32::from(HOME) << 16 | ((at.x / 24.0) as u32 * 8 + (at.y / 24.0) as u32 + 1));
    let h = w.physics.create(ObjectId(0x7000_0001), geometry, false);
    w.physics.enter_cell(h, c);
    w.physics.get_mut(h).expect("the rock").position =
        Position::new(c, Frame::new(at, Quat::IDENTITY));
    w.physics.calc_cross_cells(h, false);
}

/// Where the phantom of `name`, a character of cc first heard of standing at `(x, y, z)`, is
/// created on Bob's client.
fn shown_at(net: &mut Net, name: &str, x: f64, y: f64, z: f64) -> Option<Vec3> {
    let who = zed(name);
    let mb = net.mark("bb", "Bob");
    hand(net, &who, state_of(&who, 0x001D, x, y, z));
    created(net, "bb", "Bob", mb)
        .last()
        .and_then(|c| c.physicsdesc.position)
        .map(|p| p.frame.origin)
}

/// Divergence: V-phasing
///
/// Outdoors a phantom stands at its own height where this world has something there to stand on
/// (here a rock 4 m across): on the rock's top when its character stands that high, on this
/// world's ground beside it; one standing higher than anything here drops to the first thing
/// under it, and one lower than this world's ground stands on the ground.
#[test]
fn a_phantom_stands_at_its_own_height_on_what_this_world_has_there() {
    let mut net = alone(|_| {});
    let top = 20.0 + 4.0;
    rock(
        &mut net,
        dereth_primitives::Vec3::new(70.0, 110.0, 20.0 + 2.0),
        2.0,
    );
    let on_top = shown_at(&mut net, "Ona", 70.0, 110.0, f64::from(top)).expect("Ona is shown");
    assert!(
        (on_top.z - top).abs() < 0.02,
        "on the rock's top, at {}",
        on_top.z
    );
    let higher = shown_at(&mut net, "Hal", 70.0, 110.0, 31.0).expect("Hal is shown");
    assert!(
        (higher.z - top).abs() < 0.02,
        "a character higher up drops onto the rock, at {}",
        higher.z
    );
    let beside = shown_at(&mut net, "Bea", 76.0, 110.0, f64::from(top)).expect("Bea is shown");
    assert_eq!(beside.z, 20.0, "beside the rock, on the ground");
    let under = shown_at(&mut net, "Una", 78.0, 110.0, 12.0).expect("Una is shown");
    assert_eq!(under.z, 20.0, "never below this world's ground");
}

/// `who` sends `Movement_MoveToState` (`0xF61C`) with `raw` from where it stands on `slug`.
fn move_to_state(net: &mut Net, slug: &str, who: &str, guid: u32, raw: RawMotionState) {
    let w = net.world(slug);
    let id = w.clients[who];
    let at =
        w.ts.world
            .objects
            .get(ObjectGuid::new(guid))
            .and_then(empyrean_world::world_objects::world_object::WorldObject::location)
            .expect("where it stands");
    w.ts.send_game_action(
        id,
        &MovementMoveToState(MoveToStatePack {
            raw_motion_state: raw,
            position: PositionWire {
                objcell_id: at.cell(),
                frame: Frame {
                    origin: Vec3 {
                        x: at.position_x,
                        y: at.position_y,
                        z: at.position_z,
                    },
                    orientation: Quat {
                        w: at.rotation_w,
                        x: at.rotation_x,
                        y: at.rotation_y,
                        z: at.rotation_z,
                    },
                },
            },
            timestamps: MoveTimestamps::default(),
            contact: true,
            longjump_mode: false,
        }),
    );
}

/// The forward key held (walking).
fn forward_key() -> RawMotionState {
    RawMotionState {
        current_holdkey: Some(1),
        forward_command: Some(empyrean_entity::enums::MotionCommand::WalkForward.0),
        forward_holdkey: Some(1),
        ..RawMotionState::default()
    }
}

/// Every key released.
fn no_keys() -> RawMotionState {
    RawMotionState {
        current_holdkey: Some(1),
        ..RawMotionState::default()
    }
}

/// The states of `name` that `slug` sent the hub since `mark` (a length of [`Net::phase_sent`]).
fn states_sent(net: &Net, slug: &str, name: &str, mark: usize) -> Vec<PhaseState> {
    net.phase_sent[mark..]
        .iter()
        .filter(|(s, _)| s == slug)
        .flat_map(|(_, m)| match m {
            PhaseMessage::State { states } => states.clone(),
            _ => Vec::new(),
        })
        .filter(|s| s.who.to_string() == name)
        .collect()
}

/// Divergence: V-phasing
///
/// A tap of the forward key shorter than the paced states' half second reaches the other world
/// as it happened: a state that walks at once, then one that stands, each as its motion changed,
/// and the phantom on the other world's client walks, then stops.
#[test]
fn a_short_tap_forward_reaches_the_other_world_as_a_walk_then_a_stop() {
    let walk = empyrean_entity::enums::MotionCommand::WalkForward.0;
    let ready = empyrean_entity::enums::MotionCommand::Ready.0 & 0xFFFF;
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    net.advance(1.0);
    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    let forward = |net: &Net| -> Vec<Option<u32>> {
        states_sent(net, "aa", "Ann@aa", mark)
            .iter()
            .map(|s| s.motion.forward)
            .collect()
    };
    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    net.advance(0.1);
    assert_eq!(forward(&net), [Some(walk)], "a walk, at once");
    net.advance(0.15);
    move_to_state(&mut net, "aa", "Ann", ann().guid, no_keys());
    net.advance(0.1);
    assert_eq!(forward(&net), [Some(walk), None], "then a stop, at once");
    let motions: Vec<u32> = got::<MovementSetObjectMovement>(&mut net, "bb", "Bob", mb)
        .iter()
        .filter(|m| m.id.0 == id)
        .map(|m| {
            m.decoded_movement()
                .expect("a movement")
                .body
                .interpreted
                .expect("its state")
                .forward_command
                .map_or(ready, u32::from)
        })
        .collect();
    assert_eq!(
        motions,
        [walk & 0xFFFF, ready],
        "Bob's client walks Ann's phantom, then stops it"
    );
}

/// Divergence: V-phasing
///
/// However often a character's motion changes, the world sends at most five of its states a
/// second, and the last motion is never lost: it goes once the fifth of a second is up.
#[test]
fn a_characters_states_go_at_most_five_a_second_and_the_last_motion_goes() {
    let mut net = phased();
    net.advance(1.0);
    let mark = net.phase_sent.len();
    for i in 0..20 {
        let keys = if i % 2 == 0 { forward_key() } else { no_keys() };
        move_to_state(&mut net, "aa", "Ann", ann().guid, keys);
        net.advance(0.05);
    }
    let in_the_second = states_sent(&net, "aa", "Ann@aa", mark).len();
    assert!(
        (4..=5).contains(&in_the_second),
        "{in_the_second} states in the second"
    );
    net.advance(0.5);
    let all = states_sent(&net, "aa", "Ann@aa", mark);
    assert_eq!(
        all.last().map(|s| s.motion.forward),
        Some(None),
        "the keys were released last: {all:?}"
    );
}

/// Divergence: V-phasing
///
/// A world that moves its players itself between their clients' reports tells of a character where
/// it has moved its body by now, as good as new, however long ago its client last said anything:
/// not where its last position to the players around it was, which is up to a second old.
/// Spec: link messages: phasing: a state's place is where its world has moved its character by now.
#[test]
fn a_world_that_moves_its_players_tells_where_it_has_moved_them_by_now() {
    let mut net = phased();
    net.advance(1.0);
    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    net.advance(1.0);
    let mark = net.phase_sent.len();
    let g = ObjectGuid::new(ann().guid);
    let w = &mut net.world("aa").ts.world;
    let body = phys_ext::physics_obj(w, g).expect("her body");
    let mut on = phys_ext::position(w, body).expect("where it is");
    on.frame.origin.y += 1.5;
    phys_ext::set_position(w, body, &on);
    net.advance(0.55);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let last = states.last().expect("her new place");
    assert!(
        (last.y - 101.5).abs() < 0.01 && last.age < 0.051,
        "where the world has her, now: {last:?}"
    );
}

/// Divergence: V-phasing
///
/// On a world that does not move its players itself, a state says how long ago its character's
/// client said where it stands: one that goes at once on the client's own word is as good as new;
/// one that goes for a motion the world plays later, with nothing new from the client, is as old as
/// that word.
/// Spec: link messages: phasing: a state's age is how long ago its client said where it stands, as
/// its world counts time when it sends the state.
#[test]
fn a_states_age_is_how_long_ago_its_client_said_where_it_stands() {
    let mut net = phased();
    moves_its_players(&mut net, "aa", false);
    net.advance(1.0);
    let at = net
        .world("aa")
        .ts
        .world
        .objects
        .get(ObjectGuid::new(ann().guid))
        .and_then(empyrean_world::world_objects::world_object::WorldObject::location)
        .expect("where she stands");
    let mark = net.phase_sent.len();
    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    net.advance(0.05);
    let walk = states_sent(&net, "aa", "Ann@aa", mark);
    let [walk] = walk.as_slice() else {
        panic!("a state at once: {walk:?}");
    };
    assert!(
        walk.age < 0.051,
        "its client's word, a moment old: {}",
        walk.age
    );
    move_to_state(&mut net, "aa", "Ann", ann().guid, no_keys());
    report(
        &mut net,
        "aa",
        "Ann",
        at.position_x + 0.3,
        at.position_y,
        at.position_z,
        true,
    );
    net.advance(1.0);
    let mark = net.phase_sent.len();
    combat_mode(&mut net, "aa", "Ann", MELEE);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let fights = states
        .iter()
        .find(|s| s.motion.stance != dereth_network_protocol::phase::NON_COMBAT)
        .unwrap_or_else(|| panic!("a state in her stance: {states:?}"));
    assert!(
        (0.95..1.15).contains(&fights.age),
        "a second after her client's last word: {}",
        fights.age
    );
}

// ---- walked or put there ------------------------------------------------------------------------

/// The `Movement_SetObjectMovement` (`0xF74C`) and `Movement_PositionEvent` (`0xF748`) Bob's client
/// was sent for `id` since `mark`.
fn moves_of(
    net: &mut Net,
    id: u32,
    mark: usize,
) -> (Vec<MovementSetObjectMovement>, Vec<MovementPositionEvent>) {
    let motions = got::<MovementSetObjectMovement>(net, "bb", "Bob", mark)
        .into_iter()
        .filter(|m| m.id.0 == id)
        .collect();
    let places = got::<MovementPositionEvent>(net, "bb", "Bob", mark)
        .into_iter()
        .filter(|p| p.id.0 == id)
        .collect();
    (motions, places)
}

/// Divergence: V-phasing
///
/// A phantom whose character comes to stand a few steps ahead of it, standing still a while, is
/// walked there with the game's own movement, arriving within 0.3 m of the spot measured from its
/// own place (not from the edge of its body), and ending facing its character's way; one whose
/// character comes to stand far off is put there at once, as of a new arrival, the walk under way
/// ended first by its motion.
#[test]
fn a_phantom_is_walked_a_few_steps_ahead_and_put_at_once_far_off() {
    use dereth_protocol::movement::{MoveToArm, MovementParameters};
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    let shown = created(&mut net, "bb", "Bob", mb);
    let first = shown.first().expect("Zed is shown");
    let (id, arrival) = (first.id.0, first.physicsdesc.timestamps.teleport);
    net.advance(2.0);

    // Three meters east, the way it faces.
    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::State {
            states: vec![state_of(&z, 0x001D, 73.0, 110.0, 20.0)],
        },
    );
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(places.is_empty(), "no place to slide to: {places:?}");
    let [walk] = motions.as_slice() else {
        panic!("one movement: {motions:?}");
    };
    let body = walk.decoded_movement().expect("a movement").body;
    assert_eq!(body.movement_type, 7, "to a position");
    let Ok(Some(MoveToArm::MoveToPosition { origin, params, .. })) = body.decode_move_to() else {
        panic!("a move to a position: {body:?}");
    };
    assert_eq!(
        (origin.objcell_id & 0xFFFF, origin.origin.x, origin.origin.y),
        (0x001D, 73.0, 110.0)
    );
    let MovementParameters::MoveTo {
        bitfield,
        distance_to_object,
        fail_distance,
        walk_run_threshold,
        desired_heading,
        ..
    } = params
    else {
        panic!("a move's parameters: {params:?}");
    };
    assert_eq!(
        bitfield, 0x0001_EA4D,
        "walking by its place, not its spheres, then turning to its heading"
    );
    assert_eq!(
        (
            distance_to_object,
            fail_distance,
            walk_run_threshold,
            desired_heading
        ),
        (0.3, 8.0, 15.0, 90.0),
        "arriving within 0.3 m, giving up 5 m past the gap"
    );

    // Forty meters on: put there at once, the walk ended first.
    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::State {
            states: vec![state_of(&z, 0x001D, 113.0, 110.0, 20.0)],
        },
    );
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    let [stop] = motions.as_slice() else {
        panic!("one movement, ending the walk: {motions:?}");
    };
    assert_eq!(
        stop.decoded_movement()
            .expect("a movement")
            .body
            .movement_type,
        0,
        "its own motion, no new walk"
    );
    let [put] = places.as_slice() else {
        panic!("one place: {places:?}");
    };
    assert_eq!(put.position.origin.origin.x, 113.0);
    assert!(put.position.has_contact(), "on the ground");
    assert_ne!(
        put.position.teleport_timestamp, arrival,
        "a new arrival's stamp"
    );

    // Standing there still: nothing more.
    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::State {
            states: vec![state_of(&z, 0x001D, 113.0, 110.0, 20.0)],
        },
    );
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(motions.is_empty() && places.is_empty());
}

// ---- where the clients have it --------------------------------------------------------------------

/// `state_of`, its motion `forward` (running, walking) and facing `heading`.
fn going(
    who: &Address,
    x: f64,
    y: f64,
    heading: f64,
    forward: Option<empyrean_entity::enums::MotionCommand>,
) -> PhaseState {
    PhaseState {
        heading,
        motion: Motion {
            forward: forward.map(|c| c.0),
            ..Motion::standing()
        },
        ..state_of(who, 0x001D, x, y, 20.0)
    }
}

/// The hub hands bb `state`.
fn hand_state(net: &mut Net, state: PhaseState) {
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::State {
            states: vec![state],
        },
    );
}

/// `who` leaves the ground at (70, 110), where [`zed_standing`] has it, at `velocity`.
fn jumping(who: &Address, velocity: [f64; 3]) -> PhaseState {
    PhaseState {
        grounded: false,
        jump: Some(velocity),
        ..state_of(who, 0x001D, 70.0, 110.0, 20.0)
    }
}

/// The movement types of the `Movement_SetObjectMovement` (`0xF74C`) among `motions`.
fn movement_types(motions: &[MovementSetObjectMovement]) -> Vec<u8> {
    motions
        .iter()
        .map(|m| m.decoded_movement().expect("a movement").body.movement_type)
        .collect()
}

/// Zed of cc, shown to Bob standing at (70, 110) facing east, still a while: its stand-in id.
fn zed_standing(net: &mut Net) -> (Address, u32) {
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    let id = created(net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown");
    net.advance(3.0);
    (z, id)
}

/// Divergence: V-phasing
///
/// A phantom that has just stopped is slid to the places that come in the two seconds after,
/// never walked, however far within a walk they are: its stop carried it on. Once it has stood a
/// while, a place a few steps ahead is walked to again.
#[test]
fn a_phantom_that_stops_is_slid_to_its_next_places_never_walked() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    hand_state(
        &mut net,
        going(&z, 70.0, 110.0, 90.0, Some(MotionCommand::RunForward)),
    );
    net.advance(0.5);
    // It stops where it had run to, then its world says where its stop ended, 1.7 m on.
    hand_state(&mut net, going(&z, 72.3, 110.0, 90.0, None));
    net.advance(1.0);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 74.0, 110.0, 90.0, None));
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(motions.is_empty(), "no walk: {motions:?}");
    let [slide] = places.as_slice() else {
        panic!("one place: {places:?}");
    };
    assert_eq!(slide.position.origin.origin.x, 74.0);

    // Standing a while, three steps ahead: a walk.
    net.advance(3.0);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 77.0, 110.0, 90.0, None));
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(places.is_empty(), "{places:?}");
    assert_eq!(movement_types(&motions), [7], "a walk to the place");
}

/// Divergence: V-phasing
///
/// A running phantom is measured from where its run carried it, not from where it was last put: a
/// place that comes late, behind it on its way, sends nothing, so that the phantom is never pulled
/// back; one well off its way slides it.
#[test]
fn a_late_place_does_not_pull_a_running_phantom_back() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let run = Some(MotionCommand::RunForward);
    hand_state(&mut net, going(&z, 70.0, 110.0, 90.0, run));
    net.advance(1.0);
    // Its run carried it 4 m east; its world's place, a second old, is 2 m behind that.
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 72.0, 110.0, 90.0, run));
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(
        motions.is_empty() && places.is_empty(),
        "nothing: {motions:?} {places:?}"
    );

    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 76.0, 113.0, 90.0, run));
    net.advance(0.3);
    let (_, places) = moves_of(&mut net, id, mb);
    let [slide] = places.as_slice() else {
        panic!("off its way, a slide: {places:?}");
    };
    assert_eq!(slide.position.origin.origin.y, 113.0);
}

/// Divergence: V-phasing
///
/// A running phantom's place is where its character was as long ago as its state's age, and it has
/// run on since: a correction slides it to where its character is by now, as late as its run is
/// shown here (the age of the state that began it), its place carried on by its run for the
/// difference, however old at most a second and a half; a stop slides it to where its state says it
/// stopped, whatever its age.
/// Spec: world behaviour: where its character is by now: a moving phantom's new place is its
/// state's place carried on by its motion for its age and the time since it came, less its motion's
/// lag, 1.5 seconds at most; a stop is where its state says.
#[test]
fn a_running_phantom_is_corrected_to_where_its_character_is_by_now() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let run = Some(MotionCommand::RunForward);
    // Its run began a quarter of a second before the state that says so came.
    hand_state(
        &mut net,
        PhaseState {
            age: 0.25,
            ..going(&z, 70.0, 110.0, 90.0, run)
        },
    );
    net.advance(1.0);
    // Its run carried it to 74; its character was at 76 three quarters of a second ago, and is
    // half a second on from there as late as its run is shown: 78.
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            age: 0.75,
            ..going(&z, 76.0, 110.0, 90.0, run)
        },
    );
    net.advance(0.3);
    let (_, places) = moves_of(&mut net, id, mb);
    let [slide] = places.as_slice() else {
        panic!("a slide: {places:?}");
    };
    let at = slide.position.origin.origin;
    assert!(
        (at.x - 78.0).abs() < 1e-3 && (at.y - 110.0).abs() < 1e-3,
        "where its character is by now: {at:?}"
    );

    // It stopped at 80, as long ago: there, not on from there.
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            age: 0.4,
            ..going(&z, 80.0, 110.0, 90.0, None)
        },
    );
    net.advance(0.3);
    let (_, places) = moves_of(&mut net, id, mb);
    let [stop] = places.as_slice() else {
        panic!("a slide: {places:?}");
    };
    assert!((stop.position.origin.origin.x - 80.0).abs() < 1e-3);

    // Running again; a place half a minute old is carried on a second and a half at most.
    net.advance(3.0);
    hand_state(&mut net, going(&z, 80.0, 110.0, 90.0, run));
    net.advance(1.0);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            age: 30.0,
            ..going(&z, 86.0, 110.0, 90.0, run)
        },
    );
    net.advance(0.3);
    let (_, places) = moves_of(&mut net, id, mb);
    let [far] = places.as_slice() else {
        panic!("a slide: {places:?}");
    };
    assert!(
        (far.position.origin.origin.x - 92.0).abs() < 1e-3,
        "{:?}",
        far.position.origin.origin
    );
}

/// Divergence: V-phasing
///
/// A phantom first shown while it runs is created where its character is by now: its place
/// carried on by its run for its state's age and the time since the state came, not where its
/// character was.
/// Spec: world behaviour: a phantom that comes into sight while it moves is created where its
/// character is by now.
#[test]
fn a_phantom_first_shown_while_it_runs_is_created_where_its_character_is_by_now() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(
        &mut net,
        &z,
        PhaseState {
            age: 0.3,
            ..going(&z, 70.0, 110.0, 90.0, Some(MotionCommand::RunForward))
        },
    );
    let shown = created(&mut net, "bb", "Bob", mb);
    let c = shown.first().expect("Zed is shown");
    let x = c
        .physicsdesc
        .position
        .expect("where it stands")
        .frame
        .origin
        .x;
    // 1.2 m on for its age, and up to 1.2 m more for the time until the world next looks over its
    // players' sight.
    assert!(
        (71.2 - 1e-3..72.4).contains(&x),
        "carried on by its run: {x}"
    );
}

/// Divergence: V-phasing
///
/// A running phantom whose places climb as it goes, as up a slope (here a room this world has,
/// where it stands at its own height), is carried up it: each place is measured from where its
/// run carried it, at the height of its last place, so the climb never adds up to more than a
/// step and puts it at once. It is sent a place a second, as its clients carry it no farther in a
/// room without one, and each lies on its way.
#[test]
fn a_running_phantom_is_carried_up_a_slope_and_never_put() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x0150, 70.0, 110.0, 20.0));
    let made = created(&mut net, "bb", "Bob", mb);
    let made = made.first().expect("Zed is shown in the room");
    let (id, arrival) = (made.id.0, made.physicsdesc.timestamps.teleport);
    net.advance(3.0);
    let mb = net.mark("bb", "Bob");
    for k in 0..8_u32 {
        let k = f64::from(k);
        hand_state(
            &mut net,
            PhaseState {
                heading: 90.0,
                motion: Motion {
                    forward: Some(MotionCommand::RunForward.0),
                    ..Motion::standing()
                },
                ..state_of(&z, 0x0150, 70.0 + 2.0 * k, 110.0, 20.0 + k)
            },
        );
        net.advance(0.5);
    }
    let (_, places) = moves_of(&mut net, id, mb);
    let at: Vec<f32> = places.iter().map(|p| p.position.origin.origin.x).collect();
    assert_eq!(at, [74.0, 78.0, 82.0], "a place a second, on its way");
    assert!(
        places
            .iter()
            .all(|p| p.position.teleport_timestamp == arrival),
        "8 m up, and never put: {places:?}"
    );
}

/// Divergence: V-phasing
///
/// A client carries another player's body on by itself only 10 meters from the last position it was
/// sent for it, then slower and slower, so a phantom on its way is sent its place before that: one
/// running at 6.4 m a second every second, one walking at 2.6 every third, each place on its way, and
/// none as of a new arrival.
/// Spec: world behaviour: its motion moving it: a place on its way goes all the same before a client
/// would slow the phantom.
#[test]
fn a_phantom_on_its_way_is_sent_a_place_before_its_clients_slow_it() {
    use empyrean_entity::enums::MotionCommand;
    for (forward, speed, across, sent) in [
        (MotionCommand::RunForward, 1.6, 6.4, vec![1, 2, 3, 4, 5, 6]),
        (MotionCommand::WalkForward, 1.0, 2.6, vec![3, 6]),
    ] {
        let mut net = alone(|_| {});
        let (z, id) = zed_standing(&mut net);
        let arrival = created(&mut net, "bb", "Bob", 0)[0]
            .physicsdesc
            .timestamps
            .teleport;
        let state = |secs: f64| {
            let x = 70.0 + across * secs;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let cell = (x / 24.0) as u32 * 8 + 5;
            PhaseState {
                motion: Motion {
                    forward: Some(forward.0),
                    forward_speed: Some(speed),
                    ..Motion::standing()
                },
                ..state_of(&z, cell, x, 110.0, 20.0)
            }
        };
        let mb = net.mark("bb", "Bob");
        for secs in 0..=6 {
            hand_state(&mut net, state(f64::from(secs)));
            net.advance(1.0);
        }
        let (motions, places) = moves_of(&mut net, id, mb);
        assert_eq!(motions.len(), 1, "it starts once");
        #[allow(clippy::cast_possible_truncation)]
        let on_its_way: Vec<f32> = sent
            .iter()
            .map(|&secs| state(f64::from(secs)).x as f32)
            .collect();
        let at: Vec<f32> = places.iter().map(|p| p.position.origin.origin.x).collect();
        assert_eq!(at, on_its_way, "at {across} m a second");
        assert!(places
            .iter()
            .all(|p| p.position.teleport_timestamp == arrival));
    }
}

/// Divergence: V-phasing
///
/// A phantom is walked to its new places by itself, and its walks use up how far a client carries a
/// body from the last position it was sent for it: the walk that would go past it comes after a
/// position where the phantom stands.
#[test]
fn a_walk_its_clients_would_slow_comes_after_a_position_where_the_phantom_stands() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mut walked = |x: f64| {
        let mb = net.mark("bb", "Bob");
        hand_state(&mut net, going(&z, x, 110.0, 90.0, None));
        net.advance(4.0);
        let (motions, places) = moves_of(&mut net, id, mb);
        assert_eq!(movement_types(&motions), [7], "a walk to {x}");
        let at: Vec<f32> = places.iter().map(|p| p.position.origin.origin.x).collect();
        at
    };
    assert!(walked(74.0).is_empty() && walked(78.0).is_empty());
    assert_eq!(walked(82.0), [78.0], "12 meters from its last position");
    assert!(walked(86.0).is_empty(), "8 meters from it");
}

/// The way a position faces, in the game's degrees clockwise from north.
fn facing(p: &MovementPositionEvent) -> f64 {
    let q = p.position.orientation;
    (-2.0 * dereth_primitives::num::math::atan2(f64::from(q.z), f64::from(q.w)))
        .to_degrees()
        .rem_euclid(360.0)
}

/// The positions (`0xF748`) and motions (`0xF74C`) Bob's client received since `mark`, by their
/// opcodes, in the order they came.
fn moves_in_order(net: &mut Net, mark: usize) -> Vec<u32> {
    let w = net.world("bb");
    w.ts.received_raw(w.clients["Bob"])[mark..]
        .iter()
        .map(|m| m.opcode)
        .filter(|&o| {
            o == <MovementPositionEvent as dereth_protocol::Message>::OPCODE.0
                || o == <MovementSetObjectMovement as dereth_protocol::Message>::OPCODE.0
        })
        .collect()
}

/// Divergence: V-phasing
///
/// A phantom whose motion starts carrying it facing a way other than the one the clients have it
/// facing (it turned, and its turn's end came with its run) is turned where they have it, by a
/// position there that faces the new way, before its run: else its run would carry it along the
/// old way, and nothing its places say would bring it back to its own. A place its motion carries
/// it to, facing the way it goes, sends nothing; nor one that turned while its motion turns it.
#[test]
fn a_phantom_that_starts_running_another_way_is_turned_where_the_clients_have_it() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let run = Some(MotionCommand::RunForward);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 70.0, 110.0, 0.0, run));
    net.advance(0.1);
    let (motions, places) = moves_of(&mut net, id, mb);
    let [turn] = places.as_slice() else {
        panic!("a position that turns it: {places:?}");
    };
    let north = facing(turn);
    assert!(north.min(360.0 - north) < 0.01, "facing north, not {north}");
    assert_eq!(
        (turn.position.origin.origin.x, turn.position.origin.origin.y),
        (70.0, 110.0),
        "where the clients have it"
    );
    assert_eq!(motions.len(), 1, "and its run");
    assert_eq!(
        moves_in_order(&mut net, mb),
        [
            <MovementPositionEvent as dereth_protocol::Message>::OPCODE.0,
            <MovementSetObjectMovement as dereth_protocol::Message>::OPCODE.0
        ],
        "turned first"
    );

    net.advance(0.9);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 70.0, 113.0, 0.0, run));
    net.advance(0.1);
    let (_, places) = moves_of(&mut net, id, mb);
    assert!(places.is_empty(), "running the way it faces: {places:?}");

    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            motion: Motion {
                forward: Some(MotionCommand::RunForward.0),
                turn: Some(MotionCommand::TurnRight.0),
                ..Motion::standing()
            },
            ..going(&z, 70.0, 114.0, 30.0, None)
        },
    );
    net.advance(0.1);
    let (_, places) = moves_of(&mut net, id, mb);
    assert!(places.is_empty(), "its turn turns it: {places:?}");
}

/// Zed's state `secs` into a run east from (70, 110) at 4 m a second, turning left (its turn's speed
/// 1.5, at a player's 1.5 radians a second: 129 degrees a second), at the place and heading that run
/// and turn bring it to, `age` seconds old; and that place and heading.
fn turning_at(z: &Address, secs: f64, age: f64) -> (PhaseState, (f64, f64, f64)) {
    use empyrean_entity::enums::MotionCommand;
    let w = -1.5 * 1.5_f64;
    // Along the circle a turn carries it on: radius 4/2.25 m, its center to its left (north).
    let r = 4.0 / w.abs();
    let (x, y) = (
        70.0 + r * math::sin(w.abs() * secs),
        110.0 + r * (1.0 - math::cos(w.abs() * secs)),
    );
    let heading = (90.0 + w.to_degrees() * secs).rem_euclid(360.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cell = (x / 24.0) as u32 * 8 + (y / 24.0) as u32 + 1;
    (
        PhaseState {
            heading,
            age,
            motion: Motion {
                forward: Some(MotionCommand::RunForward.0),
                turn: Some(MotionCommand::TurnRight.0),
                turn_speed: Some(-1.5),
                ..Motion::standing()
            },
            ..state_of(z, cell, x, y, 20.0)
        },
        (x, y, heading),
    )
}

/// Divergence: V-phasing
///
/// A running phantom whose turn turns it goes along an arc, as the client carries it: its places
/// along that arc, through a third of a circle, send nothing; nor does one four tenths of a second
/// late along it, which never pulls it back; one two meters out from it, a quarter of a second old,
/// slides it to where its character is by now, a quarter of a second on along the arc and facing as
/// far round; and its stop half a meter past where its turn carried it slides it to where its state
/// says.
/// Spec: world behaviour: where its character is by now: while its motion moves it, turning too,
/// its place carried on along the arc its turn carries it on.
#[test]
fn a_running_phantom_that_turns_is_carried_along_its_arc() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    hand_state(&mut net, turning_at(&z, 0.0, 0.0).0);
    net.advance(0.5);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, turning_at(&z, 0.5, 0.0).0);
    net.advance(0.5);
    hand_state(&mut net, turning_at(&z, 0.6, 0.0).0);
    net.advance(0.25);
    hand_state(&mut net, turning_at(&z, 1.25, 0.0).0);
    net.advance(0.25);
    let (_, places) = moves_of(&mut net, id, mb);
    assert!(places.is_empty(), "along it, late, and on: {places:?}");
    // Two meters out from its arc, on its right, a quarter of a second old.
    let (state, (x, y, heading)) = turning_at(&z, 1.5, 0.25);
    let h = heading.to_radians();
    let (ox, oy) = (x + 2.0 * math::cos(h), y - 2.0 * math::sin(h));
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            x: ox,
            y: oy,
            ..state
        },
    );
    net.advance(0.1);
    let (_, places) = moves_of(&mut net, id, mb);
    let [slide] = places.as_slice() else {
        panic!("one slide: {places:?}");
    };
    let (by, now) = (turning_at(&z, 1.75, 0.0).1, slide.position.origin.origin);
    let (ex, ey) = (by.0 + 2.0 * math::cos(h), by.1 - 2.0 * math::sin(h));
    assert!(
        (f64::from(now.x) - ex).abs() < 0.1 && (f64::from(now.y) - ey).abs() < 0.1,
        "a quarter of a second on along its arc: {now:?}, not {ex},{ey}"
    );
    let turned = (facing(slide) - by.2).rem_euclid(360.0);
    assert!(
        turned.min(360.0 - turned) < 2.0,
        "facing as far round: {}",
        facing(slide)
    );
    // It stops half a meter past where its turn carried it.
    let (state, (x, y, heading)) = turning_at(&z, 2.0, 0.0);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            x: x + 0.5,
            motion: Motion::standing(),
            heading,
            ..state
        },
    );
    net.advance(0.1);
    let (_, places) = moves_of(&mut net, id, mb);
    let [stop] = places.as_slice() else {
        panic!("one slide: {places:?}");
    };
    let at = stop.position.origin.origin;
    assert!(
        (f64::from(at.x) - (x + 0.5)).abs() < 1e-3 && (f64::from(at.y) - y).abs() < 1e-3,
        "where its stop is: {at:?}"
    );
}

/// Divergence: V-phasing
///
/// When a running phantom's turn ends, the client's arc is a little off its character's (its turn
/// began and ended as late as the client heard of them): the state that ends it slides it to where
/// its character stopped turning, facing the way it goes on, before its run takes it there; the time
/// that state was held on the way adds nothing to its place, as its run goes on from there as late.
/// Spec: world behaviour: its motion moving it: a state whose way turned, its motion no longer
/// turning it, slides it to its place, facing that way.
#[test]
fn a_running_phantoms_turn_ending_sets_it_where_its_character_stopped_turning() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    hand_state(&mut net, turning_at(&z, 0.0, 0.0).0);
    net.advance(0.5);
    hand_state(&mut net, turning_at(&z, 0.5, 0.0).0);
    net.advance(0.5);
    // It stopped turning a little farther round than its clients have it, a quarter of a second ago.
    let (state, (x, y, heading)) = turning_at(&z, 0.95, 0.25);
    let way = (heading - 5.0).rem_euclid(360.0);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            heading: way,
            motion: Motion {
                forward: Some(MotionCommand::RunForward.0),
                ..Motion::standing()
            },
            ..state
        },
    );
    net.advance(0.1);
    let (_, places) = moves_of(&mut net, id, mb);
    let [set] = places.as_slice() else {
        panic!("one slide: {places:?}");
    };
    let at = set.position.origin.origin;
    assert!(
        (f64::from(at.x) - x).abs() < 1e-3 && (f64::from(at.y) - y).abs() < 1e-3,
        "where it stopped turning: {at:?}, not {x},{y}"
    );
    let off = (facing(set) - way).rem_euclid(360.0);
    assert!(
        off.min(360.0 - off) < 0.1,
        "facing its way: {}",
        facing(set)
    );
    assert_eq!(
        moves_in_order(&mut net, mb),
        [0xF748, 0xF74C],
        "then its run"
    );
}

/// Divergence: V-phasing
///
/// A running phantom's places rising as it climbs (here in a room this world has, where it stands
/// at its own height), each farther behind where its run carried it than the last, are measured for
/// their rise from the place before: a climb a body walks is never put at once, only slid.
#[test]
fn a_running_phantoms_climb_is_measured_from_its_last_place() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x0150, 70.0, 110.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown in the room");
    net.advance(3.0);
    let mb = net.mark("bb", "Bob");
    // Running east at 4 m a second; each place half a second on from the last, 1.5 m across and
    // 0.75 m up from it, falling half a meter more behind where the run carried it each time.
    for k in 0..9_u32 {
        let k = f64::from(k);
        hand_state(
            &mut net,
            PhaseState {
                heading: 90.0,
                motion: Motion {
                    forward: Some(MotionCommand::RunForward.0),
                    ..Motion::standing()
                },
                ..state_of(&z, 0x0150, 70.0 + 1.5 * k, 110.0, 20.0 + 0.75 * k)
            },
        );
        net.advance(0.5);
    }
    let (_, places) = moves_of(&mut net, id, mb);
    let made = created(&mut net, "bb", "Bob", 0);
    let arrival = made[0].physicsdesc.timestamps.teleport;
    assert_eq!(places.len(), 4, "a place a second: {places:?}");
    assert!(
        places
            .iter()
            .all(|p| p.position.teleport_timestamp == arrival),
        "never put: {places:?}"
    );
}

/// Bob's world's land at HOME rising east 0.5 m a meter, walkable.
fn uphill_east(source: &mut dereth_physics::StaticLandSource) {
    source.add_ramp_block(dereth_primitives::LandblockId(HOME), 10, 6);
}

/// Divergence: V-phasing
///
/// A phantom running up a slope a body walks is carried slower across the ground than on the
/// level, as the client carries it (straight up a slope rising half a meter a meter, 3.2 m a second
/// for a run of 4): its places, each half a second old, are carried on as much slower, so that those
/// it is sent lie where its run has it and never pull it back, however long it climbs.
#[test]
fn a_phantom_running_up_a_slope_is_carried_slower_across_and_never_pulled_back() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone_on(&[bob()], |_| {}, uphill_east);
    let z = zed("Zed");
    let ground = |x: f64| 20.0 + x / 2.0;
    let mb = net.mark("bb", "Bob");
    hand(
        &mut net,
        &z,
        state_of(&z, 0x000E, 30.0, 110.0, ground(30.0)),
    );
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown on the slope");
    net.advance(3.0);
    let mb = net.mark("bb", "Bob");
    let run = |x: f64| PhaseState {
        heading: 90.0,
        motion: Motion {
            forward: Some(MotionCommand::RunForward.0),
            ..Motion::standing()
        },
        ..state_of(&z, 0x0000, x, 110.0, ground(x))
    };
    let cell = |x: f64| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let c = (x / 24.0) as u32 * 8 + (110.0 / 24.0) as u32 + 1;
        c
    };
    hand_state(
        &mut net,
        PhaseState {
            cell: u32::from(HOME) << 16 | cell(30.0),
            ..run(30.0)
        },
    );
    net.advance(1.0);
    // Each place a second on, and half a second old.
    for k in 1..11_u32 {
        let x = 30.0 + 3.2 * (f64::from(k) - 0.5);
        hand_state(
            &mut net,
            PhaseState {
                cell: u32::from(HOME) << 16 | cell(x),
                age: 0.5,
                ..run(x)
            },
        );
        net.advance(1.0);
    }
    let (_, places) = moves_of(&mut net, id, mb);
    let at: Vec<f64> = places
        .iter()
        .map(|p| f64::from(p.position.origin.origin.x))
        .collect();
    let its_run = [3.0, 6.0, 9.0].map(|secs| 30.0 + 3.2 * secs);
    assert_eq!(
        at.len(),
        its_run.len(),
        "a place every third second: {at:?}"
    );
    for (at, by_now) in at.iter().zip(its_run) {
        assert!(
            (at - by_now).abs() < 0.01,
            "{at}, where its run has it at {by_now}"
        );
    }
}

/// Zed's state `k` seconds into its run toward Bob, south-west at 4 m a second from (80, 70) (104
/// m off Bob at (2, 2); 100, 96, 92 and 88 m at the next four), handed to bb, and a second on: what
/// Bob's client was sent for it, as the places it was given, the ids deleted, the places it was
/// created at, and the forward commands of the motions it was sent.
#[allow(clippy::type_complexity)]
fn zed_runs_in(
    net: &mut Net,
    z: &Address,
    id: u32,
    k: u32,
) -> (Vec<(f32, f32)>, Vec<u32>, Vec<(f32, f32)>, Vec<u32>) {
    use empyrean_entity::enums::MotionCommand;
    let round = |x: f32, y: f32| ((x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0);
    let (x, y) = (80.0 - 2.83 * f64::from(k), 70.0 - 2.83 * f64::from(k));
    let mb = net.mark("bb", "Bob");
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cell = (x / 24.0) as u32 * 8 + (y / 24.0) as u32 + 1;
    hand_state(
        net,
        PhaseState {
            heading: 225.0,
            motion: Motion {
                forward: Some(MotionCommand::RunForward.0),
                ..Motion::standing()
            },
            ..state_of(z, cell, x, y, 20.0)
        },
    );
    net.advance(1.0);
    let (motions, places) = moves_of(net, id, mb);
    let made = created(net, "bb", "Bob", mb)
        .iter()
        .filter(|c| c.id.0 == id)
        .filter_map(|c| c.physicsdesc.position)
        .map(|at| round(at.frame.origin.x, at.frame.origin.y))
        .collect();
    let forwards = motions
        .iter()
        .filter_map(|m| m.decoded_movement().ok()?.body.interpreted)
        .map(|st| st.forward_command.map_or(0, u32::from))
        .collect();
    (
        places
            .iter()
            .map(|p| round(p.position.origin.origin.x, p.position.origin.origin.y))
            .collect(),
        deleted(net, "bb", "Bob", mb),
        made,
        forwards,
    )
}

/// Divergence: V-phasing
///
/// A moving phantom farther from a client's player than the client moves anything stands still
/// there, whatever its motion, until it is sent a place: each place it comes to goes to that
/// client, which puts it there, and so does the first that brings it near enough again, from where
/// its motion carries it on. A client near it is sent none of them.
#[test]
fn a_moving_phantom_too_far_off_to_move_is_sent_its_places() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    walk_to(&mut net, "bb", "Bob", 2.0, 2.0);
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    // Shown already running toward Bob, 104 m off.
    hand(
        &mut net,
        &z,
        PhaseState {
            heading: 225.0,
            motion: Motion {
                forward: Some(MotionCommand::RunForward.0),
                ..Motion::standing()
            },
            ..state_of(&z, 0x001B, 80.0, 70.0, 20.0)
        },
    );
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown, 104 m off");
    net.advance(0.4);
    let sent: Vec<_> = (1..6).map(|k| zed_runs_in(&mut net, &z, id, k)).collect();
    let places: Vec<_> = sent.iter().map(|s| s.0.clone()).collect();
    assert_eq!(
        places,
        [
            vec![(77.17, 67.17)],
            vec![(74.34, 64.34)],
            vec![(71.51, 61.51)],
            vec![(68.68, 58.68)],
            vec![]
        ],
        "100 and 96 m off: put there; at 92 m once more; then no more than any that runs"
    );
    assert!(
        sent.iter().all(|s| s.1.is_empty() && s.2.is_empty()),
        "never created again: its run began with its create: {sent:?}"
    );
}

/// Divergence: V-phasing
///
/// A client plays no motion farther from its player than it moves anything: a phantom that starts
/// to run there starts in its client only once it comes near enough, playing the run's start (the
/// step from standing) then, all but standing still while it does, and would come in that much
/// behind its character. So the first place that brings it near enough creates it there again (its
/// delete, then its create, running), as a create starts a body in its motion at once; a client
/// near it all along is sent nothing of the kind.
/// Spec: world behaviour: too far off to move: the first place nearer than that, to a client sent a
/// change of its motion while it had it that far, is its delete and its create there.
#[test]
fn a_phantom_that_starts_to_run_too_far_off_to_move_is_created_again_where_it_comes_near() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    walk_to(&mut net, "bb", "Bob", 2.0, 2.0);
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001B, 80.0, 70.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown standing, 104 m off");
    net.advance(3.0);
    let run = MotionCommand::RunForward.0 & 0xFFFF;
    let started = zed_runs_in(&mut net, &z, id, 0);
    assert_eq!(
        (started.0, started.3),
        (vec![(80.0, 70.0)], vec![run]),
        "it starts to run where Bob's client moves nothing: its run, and its place"
    );
    let far: Vec<_> = (1..3).map(|k| zed_runs_in(&mut net, &z, id, k)).collect();
    assert_eq!(
        far.iter().map(|s| s.0.clone()).collect::<Vec<_>>(),
        [vec![(77.17, 67.17)], vec![(74.34, 64.34)]],
        "100 and 96 m off: put there"
    );
    let near = zed_runs_in(&mut net, &z, id, 3);
    assert_eq!(
        near,
        (vec![], vec![id], vec![(71.51, 61.51)], vec![]),
        "92 m off, near enough: deleted and created there, and nothing more"
    );
    let again = as_shown(&mut net, id, mb);
    let made = again.iter().rfind(|(o, _)| *o == 0xF745).expect("created");
    assert_eq!(stance_and_forward(made).1, run, "running");
    let order = {
        let w = net.world("bb");
        w.ts.received_raw(w.clients["Bob"])[mb..]
            .iter()
            .filter(|m| m.body.get(..4) == Some(&id.to_le_bytes()[..]))
            .map(|m| m.opcode)
            .filter(|o| [0xF745, 0xF747].contains(o))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        order[order.len() - 2..],
        [0xF747, 0xF745],
        "its delete first: {order:x?}"
    );
    let on = zed_runs_in(&mut net, &z, id, 4);
    assert_eq!(
        on,
        (vec![(68.68, 58.68)], vec![], vec![], vec![]),
        "then its places alone, as of any that runs"
    );
}

/// Divergence: V-phasing
///
/// A walk under way whose place moves on by more than its arrival is replaced by a walk to the new
/// place alone: the new move-to cancels the old one, as any movement does.
#[test]
fn a_walk_replaced_by_another_sends_the_new_walk_alone() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    hand_state(&mut net, going(&z, 73.0, 110.0, 90.0, None));
    net.advance(0.3);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 76.0, 110.0, 90.0, None));
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(places.is_empty(), "{places:?}");
    assert_eq!(
        movement_types(&motions),
        [7],
        "the new walk, nothing before it"
    );
}

fn cy() -> Seed {
    seed("cy", 0x5000_0002, "Cy")
}

/// Divergence: V-phasing
///
/// A player who comes to see a phantom other players' clients hold already is shown it where its
/// character is by now, its motion having carried it on from its last place, not where that was.
#[test]
fn a_player_who_comes_to_see_a_moving_phantom_is_shown_it_where_its_character_is_by_now() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone_with(&[bob(), cy()], |_| {});
    let (z, _) = zed_standing(&mut net);
    hand_state(
        &mut net,
        going(&z, 70.0, 110.0, 90.0, Some(MotionCommand::RunForward)),
    );
    net.advance(0.5);
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    net.advance(0.5);
    let shown = created(&mut net, "bb", "Cy", 0);
    let c = shown.first().expect("Cy is shown Zed");
    let x = c
        .physicsdesc
        .position
        .expect("where it stands")
        .frame
        .origin
        .x;
    assert!(x > 73.0, "carried on by its run, not at 70: {x}");
}

/// Divergence: V-phasing
///
/// However late a state of a fast runner is, a player who comes to see it is shown it no farther on
/// than the eight places the world looks at for one state, 16 meters: what is farther waits for the
/// next state.
#[test]
fn a_late_state_of_a_fast_runner_carries_its_phantom_on_at_most_sixteen_meters() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone_with(&[bob(), cy()], |_| {});
    let (z, _) = zed_standing(&mut net);
    // Its run begins in time; a later state says where it was a second and a half ago.
    let mut run = going(&z, 50.0, 110.0, 90.0, Some(MotionCommand::RunForward));
    run.motion.forward_speed = Some(4.0);
    hand_state(&mut net, run.clone());
    net.advance(0.3);
    hand_state(
        &mut net,
        PhaseState {
            age: 1.5,
            x: 70.0,
            ..run
        },
    );
    net.advance(0.05);
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    net.advance(0.5);
    let shown = created(&mut net, "bb", "Cy", 0);
    let c = shown.first().expect("Cy is shown Zed");
    let x = c
        .physicsdesc
        .position
        .expect("where it stands")
        .frame
        .origin
        .x;
    assert!(
        (84.0..=86.1).contains(&x),
        "16 meters on of the 24 its run would carry it: {x}"
    );
}

/// Divergence: V-phasing
///
/// A new phantom's first action is stamped where a client takes a new object's actions from, as any
/// object's is: a client drops an action stamped far ahead of the first it knows, and every new
/// phantom must be seen to wave.
#[test]
fn a_new_phantom_s_first_action_is_stamped_within_a_new_client_s_reach() {
    use empyrean_entity::enums::MotionCommand;
    for _ in 0..8 {
        let mut net = alone(|_| {});
        let (z, id) = zed_standing(&mut net);
        let mb = net.mark("bb", "Bob");
        hand_state(
            &mut net,
            PhaseState {
                actions: vec![dereth_network_protocol::phase::Action {
                    command: MotionCommand::Wave.0,
                    speed: None,
                }],
                ..state_of(&z, 0x001D, 70.0, 110.0, 20.0)
            },
        );
        net.advance(0.3);
        let (motions, _) = moves_of(&mut net, id, mb);
        let stamps: Vec<u16> = motions
            .iter()
            .filter_map(|m| m.decoded_movement().ok()?.body.interpreted)
            .flat_map(|s| s.actions)
            .map(|a| a.stamp_and_autonomy & 0x7FFF)
            .collect();
        assert!(!stamps.is_empty(), "the wave goes");
        assert!(stamps.iter().all(|&s| s > 0 && s < 0x4000), "{stamps:x?}");
    }
}

/// Divergence: V-phasing
///
/// A change of a phantom's motion within a tenth of a second of its leaving the ground waits until
/// that time is past (the client keeps the velocity it is given only once it has left the
/// ground), then goes of itself, with what it began.
#[test]
fn a_change_of_motion_just_after_a_takeoff_waits_a_tenth_of_a_second() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let up = PhaseState {
        grounded: false,
        jump: Some([0.0, 4.0, 6.0]),
        ..state_of(&z, 0x001D, 70.0, 110.0, 20.0)
    };
    let running = PhaseState {
        grounded: false,
        ..going(&z, 70.0, 111.0, 90.0, Some(MotionCommand::RunForward))
    };
    let waving = PhaseState {
        actions: vec![dereth_network_protocol::phase::Action {
            command: MotionCommand::Wave.0,
            speed: None,
        }],
        ..running.clone()
    };
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, up);
    hand_state(&mut net, waving);
    net.advance(0.05);
    let opcodes: Vec<u32> = phantom_messages(&mut net, id, mb)
        .iter()
        .map(|(o, _)| *o)
        .collect();
    assert_eq!(opcodes, [0xF74C, 0xF74E], "the takeoff alone");
    let mb = net.mark("bb", "Bob");
    net.advance(0.1);
    let opcodes: Vec<u32> = phantom_messages(&mut net, id, mb)
        .iter()
        .map(|(o, _)| *o)
        .collect();
    assert_eq!(opcodes, [0xF74C], "then its new motion");
    let after = net.mark("bb", "Bob");
    hand_state(&mut net, running);
    net.advance(0.05);
    assert!(phantom_messages(&mut net, id, after).is_empty(), "once");
    let (motions, _) = moves_of(&mut net, id, mb);
    let st = motions[0]
        .decoded_movement()
        .expect("a movement")
        .body
        .interpreted
        .expect("its state");
    assert_eq!(
        st.actions
            .iter()
            .map(|a| u32::from(a.command_index))
            .collect::<Vec<_>>(),
        [MotionCommand::Wave.0 & 0xFFFF],
        "with the wave it began"
    );
}

/// Divergence: V-phasing
///
/// A walk's pace is the gap over the time since the clients were last sent the phantom's place, so
/// that a state handed again just before the next one (as when its world's view changes, crossing
/// into another block) never makes the walk to the next a sprint.
#[test]
fn a_state_handed_again_just_before_the_next_never_makes_a_walk_sprint() {
    use dereth_protocol::movement::MoveToArm;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    hand_state(&mut net, going(&z, 73.0, 110.0, 90.0, None));
    net.advance(0.6);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 73.0, 110.0, 90.0, None));
    hand_state(&mut net, going(&z, 78.0, 110.0, 90.0, None));
    net.advance(0.1);
    let (motions, _) = moves_of(&mut net, id, mb);
    let walks: Vec<f32> = motions
        .iter()
        .filter_map(|m| {
            let body = m.decoded_movement().ok()?.body;
            match body.decode_move_to() {
                Ok(Some(MoveToArm::MoveToPosition { run_rate, .. })) => Some(run_rate),
                _ => None,
            }
        })
        .collect();
    let [rate] = walks.as_slice() else {
        panic!("one walk: {motions:?}");
    };
    assert!(
        (1.9..2.3).contains(rate),
        "5 m in 0.6 s: a run at about 2.1, not a sprint: {rate}"
    );
}

/// HOME with a band just too steep to walk: flat (20 m) to x 72, then rising 28 m over each 24 m
/// east (1.17 a meter; a body walks up to 1.1256).
fn steep_east(source: &mut dereth_physics::StaticLandSource) {
    let mut heights = [10_u8; 81];
    for (i, column) in heights.chunks_mut(9).enumerate() {
        #[allow(clippy::cast_possible_truncation)] // a few columns
        let h = 10 + 14 * (i.saturating_sub(3) as u8);
        column.fill(h);
    }
    let block = dereth_physics::LandblockCollision::build(
        dereth_primitives::LandblockId(HOME),
        Box::new(heights),
        Box::new([0; 81]),
        false,
        8,
        dereth_physics::source::LandSource::height_table(source),
    )
    .expect("a block");
    source.add_block(block);
}

/// Divergence: V-phasing
///
/// A phantom running onto ground too steep to walk here, where the client moves no body by its
/// motion, is not carried by it: each place its character runs to slides it there, so that it
/// glides along rather than running in place and then gliding the whole way at its stop.
#[test]
fn a_phantom_running_on_ground_too_steep_here_slides_from_place_to_place() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone_on(&[bob()], |_| {}, steep_east);
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 80.0, 110.0, 20.0));
    let shown = created(&mut net, "bb", "Bob", mb);
    let c = shown.first().expect("Zed is shown on the slope");
    let (id, arrival) = (c.id.0, c.physicsdesc.timestamps.teleport);
    net.advance(3.0);
    // North, across the slope, at one height.
    let run = Some(MotionCommand::RunForward);
    hand_state(&mut net, going(&z, 80.0, 110.0, 0.0, run));
    net.advance(0.5);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 80.0, 112.0, 0.0, run));
    net.advance(0.1);
    let (_, places) = moves_of(&mut net, id, mb);
    let [slide] = places.as_slice() else {
        panic!("a slide to where it ran: {places:?}");
    };
    assert_eq!(slide.position.origin.origin.y, 112.0);
    assert_eq!(
        slide.position.teleport_timestamp, arrival,
        "a glide, not a placement"
    );
}

/// Divergence: V-phasing
///
/// A walk no later motion ends is ended once its time is up (three seconds to turn, its length at
/// a walk, a second to spare), by the phantom's own motion and a slide to its place facing its
/// character's way, so that a walk that never arrives never goes on circling. Its places within
/// 0.3 m of where it walks to send nothing.
#[test]
fn a_walk_nothing_else_ends_is_ended_by_its_motion_and_a_slide() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 73.0, 110.0, 90.0, None));
    net.advance(0.3);
    let (motions, _) = moves_of(&mut net, id, mb);
    assert_eq!(movement_types(&motions), [7], "a walk");
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 73.1, 110.0, 180.0, None));
    net.advance(4.0);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(
        motions.is_empty() && places.is_empty(),
        "nothing yet: {motions:?} {places:?}"
    );
    net.advance(1.5);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert_eq!(
        movement_types(&motions),
        [0],
        "its own motion ends the walk"
    );
    let [slide] = places.as_slice() else {
        panic!("and a slide: {places:?}");
    };
    assert_eq!(
        (
            slide.position.origin.origin.x,
            slide.position.origin.origin.y
        ),
        (73.0, 110.0),
        "to where it walked to"
    );
    let r = slide.position.orientation;
    let heading = phase::heading_of(dereth_primitives::space::Quat::new(r.w, r.x, r.y, r.z));
    assert!(
        (heading - 180.0).abs() < 0.1,
        "facing the newest way: {heading}"
    );
}

/// The `Item_SetState` (`0xF74B`), `Movement_SetObjectMovement` (`0xF74C`), `Movement_VectorUpdate`
/// (`0xF74E`) and `Movement_PositionEvent` (`0xF748`) Bob's client was sent for `id` since `mark`, as
/// `(opcode, body)`.
fn phantom_messages(net: &mut Net, id: u32, mark: usize) -> Vec<(u32, Vec<u8>)> {
    let w = net.world("bb");
    w.ts.received_raw(w.clients["Bob"])[mark..]
        .iter()
        .filter(|m| [0xF74B, 0xF74C, 0xF74E, 0xF748].contains(&m.opcode))
        .filter(|m| m.body.get(..4) == Some(&id.to_le_bytes()[..]))
        .map(|m| (m.opcode, m.body.clone()))
        .collect()
}

/// Whether an `Item_SetState` body says the object falls.
fn falls(body: &[u8]) -> bool {
    u32::from_le_bytes(body[4..8].try_into().expect("a state")) & GRAVITY != 0
}

/// Divergence: V-phasing
///
/// A phantom falls as any player does, all the while: a jump gives it its velocity, standing still
/// as it leaves the ground, and its client flies it and brings it down; a change of its motion in the
/// air still reaches it; and its landing gives it its motion and its place, to which it glides. A
/// fall with no jump sends nothing. Nothing of it changes its physics state.
/// Spec: world behaviour: a jump.
#[test]
fn a_phantom_flies_and_lands_by_its_own_weight() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let arrival = created(&mut net, "bb", "Bob", 0)[0]
        .physicsdesc
        .timestamps
        .teleport;
    let opcodes = |sent: &[(u32, Vec<u8>)]| sent.iter().map(|(o, _)| *o).collect::<Vec<_>>();
    let run = Some(MotionCommand::RunForward);

    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, jumping(&z, [0.0, 4.0, 6.0]));
    net.advance(0.3);
    let up = phantom_messages(&mut net, id, mb);
    assert_eq!(
        opcodes(&up),
        [0xF74C, 0xF74E, 0xF74C],
        "it stands, flies, and is sent its own motion for when it lands"
    );
    let v = &up[1].1;
    assert_eq!((f32_at(v, 4), f32_at(v, 8), f32_at(v, 12)), (0.0, 4.0, 6.0));

    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            grounded: false,
            ..going(&z, 70.0, 111.0, 90.0, run)
        },
    );
    net.advance(0.9);
    let turned = phantom_messages(&mut net, id, mb);
    assert_eq!(opcodes(&turned), [0xF74C], "its new motion, and no place");

    // 1.22 seconds and 4.9 meters on, it is down.
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 70.0, 114.9, 90.0, run));
    net.advance(0.3);
    let down = phantom_messages(&mut net, id, mb);
    assert_eq!(opcodes(&down), [0xF74C, 0xF748], "its motion and its place");
    let at =
        dereth_protocol::read_body_padded::<MovementPositionEvent>(&down[1].1).expect("a position");
    assert_eq!(at.position.origin.origin.y, 114.9);
    assert_eq!(at.position.teleport_timestamp, arrival, "it glides there");

    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            grounded: false,
            ..going(&z, 71.0, 114.9, 90.0, run)
        },
    );
    net.advance(0.3);
    assert!(
        phantom_messages(&mut net, id, mb).is_empty(),
        "a fall with no jump"
    );
}

/// Divergence: V-phasing
///
/// A phantom that jumps as it runs leaves the ground standing, as its client needs to keep the
/// velocity it is given, and is sent its run again a tenth of a second later, which its clients play
/// the moment it lands: it lands running, as a player does, though its character's landing comes
/// late.
/// Spec: world behaviour: a jump.
#[test]
fn a_phantom_that_jumps_as_it_runs_lands_running() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let run = Some(MotionCommand::RunForward);
    hand_state(&mut net, going(&z, 70.0, 110.0, 90.0, run));
    net.advance(0.3);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            grounded: false,
            jump: Some([0.0, 8.0, 5.0]),
            ..going(&z, 70.0, 112.0, 90.0, run)
        },
    );
    net.advance(0.05);
    let off = phantom_messages(&mut net, id, mb);
    let forward = |m: &(u32, Vec<u8>)| stance_and_forward(m).1;
    let motions: Vec<_> = off.iter().filter(|(o, _)| *o == 0xF74C).collect();
    assert_eq!(motions.len(), 1, "{off:?}");
    assert_eq!(
        forward(motions[0]),
        MotionCommand::Ready.0 & 0xFFFF,
        "it leaves standing"
    );
    let mb = net.mark("bb", "Bob");
    net.advance(0.1);
    let owed = phantom_messages(&mut net, id, mb);
    assert_eq!(owed.len(), 1, "{owed:?}");
    assert_eq!(owed[0].0, 0xF74C);
    assert_eq!(
        forward(&owed[0]),
        MotionCommand::RunForward.0 & 0xFFFF,
        "and runs as it lands"
    );
    let mb = net.mark("bb", "Bob");
    net.advance(0.4);
    assert!(phantom_messages(&mut net, id, mb).is_empty(), "once");
}

/// What Bob's client was sent of the object `id` since `mark`, in order: its creates, deletions,
/// states, motions, velocities and places, as `(opcode, body)`.
fn as_shown(net: &mut Net, id: u32, mark: usize) -> Vec<(u32, Vec<u8>)> {
    let w = net.world("bb");
    w.ts.received_raw(w.clients["Bob"])[mark..]
        .iter()
        .filter(|m| [0xF745, 0xF747, 0xF74B, 0xF74C, 0xF74E, 0xF748].contains(&m.opcode))
        .filter(|m| m.body.get(..4) == Some(&id.to_le_bytes()[..]))
        .map(|m| (m.opcode, m.body.clone()))
        .collect()
}

/// The stance and forward command of the motion a message carries, a `Movement_SetObjectMovement`
/// (`0xF74C`) or an `Item_CreateObject` (`0xF745`), the forward command `Ready` when it names none.
fn stance_and_forward((opcode, body): &(u32, Vec<u8>)) -> (u32, u32) {
    use dereth_protocol::movement::MovementBody;
    use empyrean_entity::enums::MotionCommand;
    let movement = if *opcode == 0xF745 {
        let c = dereth_protocol::read_body_padded::<ItemCreateObject>(body).expect("a create");
        let (bytes, _) = c.0.physicsdesc.movement.expect("its motion");
        MovementBody::read(&mut dereth_protocol::Reader::new(&bytes)).expect("a movement")
    } else {
        dereth_protocol::read_body_padded::<MovementSetObjectMovement>(body)
            .expect("a motion")
            .decoded_movement()
            .expect("a movement")
            .body
    };
    let st = movement.interpreted.expect("its state");
    (
        st.current_style.map_or(0, u32::from),
        st.forward_command
            .map_or(MotionCommand::Ready.0 & 0xFFFF, u32::from),
    )
}

/// The opcodes of `messages`, and whether each `Item_CreateObject` or `Item_SetState` among them
/// makes the object fall.
fn opcodes_and_falls(messages: &[(u32, Vec<u8>)]) -> Vec<(u32, Option<bool>)> {
    messages
        .iter()
        .map(|(opcode, body)| match *opcode {
            0xF745 => {
                let c = dereth_protocol::read_body_padded::<ItemCreateObject>(body)
                    .expect("a create")
                    .0;
                (*opcode, Some(c.physicsdesc.state & GRAVITY != 0))
            }
            0xF74B => (*opcode, Some(falls(body))),
            _ => (*opcode, None),
        })
        .collect()
}

/// Divergence: V-phasing
///
/// A phantom is created falling, as any player is, whether its character stands or is in the air, in
/// its character's motion, and is given nothing more: the client plays a newly created body's motion
/// as a fall until it meets the ground, which it does at once where it is put, or as its fall ends.
#[test]
fn a_phantom_is_created_falling_as_any_player_and_is_given_nothing_more() {
    use empyrean_entity::enums::{MotionCommand, MotionStance};
    for grounded in [true, false] {
        let mut net = alone(|_| {});
        let z = zed("Zed");
        let mb = net.mark("bb", "Bob");
        hand(
            &mut net,
            &z,
            PhaseState {
                grounded,
                ..state_of(&z, 0x001D, 70.0, 110.0, 20.0)
            },
        );
        let id = created(&mut net, "bb", "Bob", mb)
            .first()
            .map(|c| c.id.0)
            .expect("Zed is shown");
        let sent = as_shown(&mut net, id, mb);
        assert_eq!(opcodes_and_falls(&sent), [(0xF745, Some(true))]);
        assert_eq!(
            stance_and_forward(&sent[0]),
            (
                MotionStance::NonCombat.0 & 0xFFFF,
                MotionCommand::Ready.0 & 0xFFFF
            ),
            "standing in its stance"
        );
    }
}

/// Divergence: V-phasing
///
/// A phantom standing on ground too steep to walk here is created not falling, since a falling
/// body slides down such ground, and is given its motion at once, which a body that does not fall
/// plays as it is.
#[test]
fn a_phantom_created_on_ground_too_steep_here_never_falls_and_takes_its_motion() {
    let mut net = alone_on(&[bob()], |_| {}, steep_east);
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 80.0, 110.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown on the slope");
    assert_eq!(
        opcodes_and_falls(&as_shown(&mut net, id, mb)),
        [(0xF745, Some(false)), (0xF74C, None)]
    );
}

/// Divergence: V-phasing
///
/// A phantom that comes onto ground too steep to walk here is told that it falls no more before its
/// place there, since a falling body slides down such ground, and that it falls again as it comes
/// off it; it is held at edges all along.
#[test]
fn a_phantom_falls_no_more_on_ground_too_steep_here_and_again_past_it() {
    let mut net = alone_on(&[bob()], |_| {}, steep_east);
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x0015, 71.5, 110.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown before the slope");
    for (x, falls_there) in [(72.5, false), (71.5, true)] {
        let mb = net.mark("bb", "Bob");
        let cell = if x < 72.0 { 0x0015 } else { 0x001D };
        hand_state(&mut net, state_of(&z, cell, x, 110.0, 20.0));
        net.advance(0.1);
        let sent = as_shown(&mut net, id, mb);
        assert_eq!(
            opcodes_and_falls(&sent),
            [(0xF74B, Some(falls_there)), (0xF748, None)],
            "at {x}"
        );
        let state = u32::from_le_bytes(sent[0].1[4..8].try_into().expect("a state"));
        assert_ne!(state & EDGE_SLIDE, 0);
    }
}

/// Divergence: V-phasing
///
/// A phantom more than a meter from the place its character left the ground is put there first,
/// at once, before it is set flying.
#[test]
fn a_phantom_away_from_where_it_jumps_is_put_there_first() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            grounded: false,
            jump: Some([0.0, 4.0, 6.0]),
            ..state_of(&z, 0x001D, 73.0, 110.0, 20.0)
        },
    );
    net.advance(0.3);
    let up = phantom_messages(&mut net, id, mb);
    let opcodes: Vec<u32> = up.iter().map(|(o, _)| *o).collect();
    assert_eq!(opcodes, [0xF748, 0xF74C, 0xF74E, 0xF74C]);
    let put =
        dereth_protocol::read_body_padded::<MovementPositionEvent>(&up[0].1).expect("a position");
    assert_eq!(put.position.origin.origin.x, 73.0);
    let was = created(&mut net, "bb", "Bob", 0)
        .iter()
        .find(|c| c.id.0 == id)
        .expect("its create")
        .physicsdesc
        .timestamps
        .teleport;
    assert_ne!(put.position.teleport_timestamp, was, "at once");
}

// ---- what a world says of its own characters ----------------------------------------------------

/// Divergence: V-phasing
///
/// The state that goes as a character's motion changes is at the place and heading its client
/// gave with that change, even before the world has moved its body there (the world applies a
/// client's place at its next physics pass, and its link may be served first).
#[test]
fn a_stop_goes_at_the_place_and_heading_the_client_stopped_at() {
    use empyrean_entity::enums::{MotionCommand, MotionStance};
    use empyrean_world::entity::motion::Motion as Shown;
    use empyrean_world::world_objects::player_networking;
    let mut net = phased();
    plays(
        &mut net,
        "aa",
        ann().guid,
        &Shown::new(MotionStance::NonCombat, MotionCommand::WalkForward, 1.0),
        true,
    );
    net.advance(0.25);
    let mark = net.phase_sent.len();
    let w = &mut net.world("aa").ts.world;
    let g = ObjectGuid::new(ann().guid);
    let was = w
        .objects
        .get(g)
        .and_then(empyrean_world::world_objects::world_object::WorldObject::location)
        .expect("where she stands");
    // Her client says she stopped 1.4 m on, facing 30 degrees; the world has not moved her yet.
    let mut stop = was;
    stop.position_y += 1.4;
    let r = phase::rotation_of(30.0);
    (
        stop.rotation_w,
        stop.rotation_x,
        stop.rotation_y,
        stop.rotation_z,
    ) = (r.w, r.x, r.y, r.z);
    player_networking::set_requested_location(w, g, stop, false);
    let ready = Shown::new(MotionStance::NonCombat, MotionCommand::Ready, 1.0);
    empyrean_world::world_objects::world_object_networking::shims::set_current_motion_state(
        w,
        g,
        Some(ready.clone()),
    );
    empyrean_world::world_objects::world_object_networking::enqueue_broadcast_motion(
        w, g, &ready, None, None,
    );
    federation::tick(w);
    net.pump();
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let stop_state = states
        .iter()
        .find(|s| s.motion.forward.is_none())
        .expect("the stop goes at once");
    assert!(
        (stop_state.y - f64::from(was.position_y + 1.4)).abs() < 1e-3
            && (stop_state.heading - 30.0).abs() < 0.1,
        "at the stop's own place and heading: {stop_state:?}"
    );
}

/// The motion the world plays for `who` on `slug`: `motion` shown to the players around it, as a
/// cast's gesture is (`kept` sets it as the character's motion first, as an emote is).
fn plays(
    net: &mut Net,
    slug: &str,
    who: u32,
    motion: &empyrean_world::entity::motion::Motion,
    kept: bool,
) {
    use empyrean_world::world_objects::world_object_networking as networking;
    let w = &mut net.world(slug).ts.world;
    let g = ObjectGuid::new(who);
    if kept {
        networking::shims::set_current_motion_state(w, g, Some(motion.clone()));
    }
    networking::enqueue_broadcast_motion(w, g, motion, None, None);
}

/// Divergence: V-phasing
///
/// A cast's gesture, which the world shows the players around the caster without keeping it as
/// the caster's motion, reaches the other world as the state's motion, in the magic stance, and
/// the phantom plays it; an emote the world keeps as the character's motion goes as an action
/// alone, never also as its motion.
#[test]
fn a_cast_gesture_reaches_the_phantom_and_an_emote_goes_once() {
    use empyrean_entity::enums::{MotionCommand, MotionStance};
    use empyrean_world::entity::motion::Motion as Shown;
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    net.advance(1.0);
    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    let heal = Shown::new(MotionStance::Magic, MotionCommand::MagicHeal, 2.0);
    plays(&mut net, "aa", ann().guid, &heal, false);
    net.advance(0.2);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let cast = states.first().expect("the gesture goes at once");
    assert_eq!(
        (
            cast.motion.stance,
            cast.motion.forward,
            cast.motion.forward_speed
        ),
        (
            MotionStance::Magic.0,
            Some(MotionCommand::MagicHeal.0),
            Some(2.0)
        )
    );
    let motions: Vec<MovementSetObjectMovement> = got(&mut net, "bb", "Bob", mb);
    let st = motions
        .iter()
        .filter(|m| m.id.0 == id)
        .find_map(|m| m.decoded_movement().ok()?.body.interpreted)
        .expect("the phantom's motion");
    assert_eq!(
        st.forward_command.map(u32::from),
        Some(MotionCommand::MagicHeal.0 & 0xFFFF),
        "the phantom plays the gesture"
    );

    net.advance(1.0);
    let mark = net.phase_sent.len();
    let wave = Shown::new(MotionStance::NonCombat, MotionCommand::Wave, 1.0);
    plays(&mut net, "aa", ann().guid, &wave, true);
    net.advance(0.2);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let s = states.first().expect("the wave goes at once");
    assert_eq!(
        s.actions.iter().map(|a| a.command).collect::<Vec<_>>(),
        [MotionCommand::Wave.0],
        "as an action"
    );
    assert_eq!(s.motion.forward, None, "and not as its motion too");
}

/// Ann on aa jumps (`Movement_Jump`) at `velocity`, saying she leaves the ground at `(x, y)`.
fn jump_from(net: &mut Net, velocity: [f32; 3], x: f32, y: f32) {
    use dereth_protocol::movement::{JumpPack, MovementJump};
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cell = u32::from(HOME) << 16 | ((x / 24.0) as u32 * 8 + (y / 24.0) as u32 + 1);
    let w = net.world("aa");
    let c = w.clients["Ann"];
    w.ts.send_game_action(
        c,
        &MovementJump(JumpPack {
            extent: 1.0,
            velocity: Vec3 {
                x: velocity[0],
                y: velocity[1],
                z: velocity[2],
            },
            position: PositionWire {
                objcell_id: cell,
                frame: Frame {
                    origin: Vec3 { x, y, z: 20.0 },
                    orientation: Quat {
                        w: 1.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                },
            },
            timestamps: MoveTimestamps::default(),
        }),
    );
}

/// `who` on `slug` reports where it stands (`Movement_AutonomousPosition`), on the ground or not.
fn report(net: &mut Net, slug: &str, who: &str, x: f32, y: f32, z: f32, contact: bool) {
    report_in(net, slug, who, HOME, [x, y, z], contact);
}

/// [`report`], at a place in `block`.
fn report_in(net: &mut Net, slug: &str, who: &str, block: u16, [x, y, z]: [f32; 3], contact: bool) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cell = u32::from(block) << 16 | ((x / 24.0) as u32 * 8 + (y / 24.0) as u32 + 1);
    let w = net.world(slug);
    let id = w.clients[who];
    w.ts.send_game_action(
        id,
        &MovementAutonomousPosition(AutonomousPosition {
            position: PositionWire {
                objcell_id: cell,
                frame: Frame {
                    origin: Vec3 { x, y, z },
                    orientation: Quat {
                        w: 1.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                },
            },
            timestamps: MoveTimestamps::default(),
            contact: u8::from(contact),
        }),
    );
}

/// Divergence: V-phasing
///
/// A running jump leaves from the place the client's jump says, and is in the air until the client
/// says it stands again: a place it reports in mid-air lands nothing, however soon the world's own
/// body comes down there, and the landing goes at the place the client says it stands, from where it
/// goes on as before.
#[test]
fn a_running_jump_leaves_and_lands_where_the_client_says() {
    let mut net = phased();
    report(&mut net, "aa", "Ann", 60.0, 100.0, 20.0, true);
    net.advance(1.0);
    let mark = net.phase_sent.len();
    jump_from(&mut net, [0.0, 4.0, 4.0], 61.0, 101.0);
    net.advance(0.5);
    // On its way down, half a meter up; the world's body put there lands within a quarter second.
    report(&mut net, "aa", "Ann", 61.0, 103.0, 20.5, false);
    net.advance(0.7);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let takeoff = states.first().expect("the jump goes at once");
    assert!(takeoff.jump.is_some() && !takeoff.grounded);
    assert_eq!(
        (takeoff.x, takeoff.y),
        (61.0, 101.0),
        "where the client left the ground"
    );
    assert!(
        takeoff.age < 0.1,
        "as new as the jump, not as her last report: {}",
        takeoff.age
    );
    assert!(
        states.iter().all(|s| !s.grounded),
        "nothing lands it in mid-air: {states:?}"
    );
    report(&mut net, "aa", "Ann", 61.0, 104.0, 20.0, true);
    net.advance(0.05);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let landing = states.last().expect("its landing");
    assert!(landing.grounded, "{states:?}");
    assert_eq!(
        (landing.x, landing.y),
        (61.0, 104.0),
        "where the client stands"
    );
    // Her jump is over: she is wherever she goes from there (her world's body of her slides on a
    // little as it lands).
    report(&mut net, "aa", "Ann", 61.0, 107.0, 20.0, true);
    net.advance(0.6);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let on = states.last().expect("her next place");
    assert!(
        (on.x - 61.0).abs() < 0.01 && (107.0..107.4).contains(&on.y),
        "and walks on: {on:?}"
    );
}

/// Divergence: V-phasing
///
/// A jump in place, after which the client says nothing of where it stands, lands once its flight
/// is over and its body here stands again, at the place it left from.
#[test]
fn a_jump_in_place_lands_once_its_flight_is_over() {
    let mut net = phased();
    net.advance(1.0);
    let mark = net.phase_sent.len();
    jump_from(&mut net, [0.0, 0.0, 4.0], 60.0, 100.0);
    net.advance(1.0);
    assert!(
        states_sent(&net, "aa", "Ann@aa", mark)
            .iter()
            .all(|s| !s.grounded),
        "still in the air a second on"
    );
    net.advance(2.5);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let landing = states
        .iter()
        .find(|s| s.grounded)
        .expect("landed within its flight and two seconds");
    assert_eq!((landing.x, landing.y), (60.0, 100.0));
}

// ---- what a phantom holds ------------------------------------------------------------------------

/// A new object of `wcid` in `slug`'s world (not in its landblocks).
fn new_object(net: &mut Net, slug: &str, wcid: u32) -> ObjectGuid {
    use empyrean_world::managers::guid_manager;
    use empyrean_world::world_objects::world_object::CtorEnv;
    let w = &mut net.world(slug).ts.world;
    let weenie = w.content.get_cached_weenie(wcid).expect("its weenie");
    let guid = guid_manager::new_dynamic_guid(w);
    let o = CtorEnv::with_world(w, |env| {
        empyrean_world::factories::world_object_factory::create_world_object(
            env,
            Some(weenie),
            guid,
        )
    })
    .expect("constructible");
    w.objects.insert(o).expect("a new object");
    guid
}

/// What `slug` sent the hub of what `name` holds since `mark`.
fn held_sent(net: &Net, slug: &str, name: &str, mark: usize) -> Vec<Held> {
    net.phase_sent[mark..]
        .iter()
        .filter(|(s, _)| s == slug)
        .flat_map(|(_, m)| match m {
            PhaseMessage::Held { held } => held.clone(),
            _ => Vec::new(),
        })
        .filter(|h| h.who.to_string() == name)
        .collect()
}

/// The held objects Bob's client was created since `mark` (objects of the block kept for them).
fn held_created(net: &mut Net, who: &str, mark: usize) -> Vec<ObjectCreatePayload> {
    got::<ItemCreateObject>(net, "bb", who, mark)
        .into_iter()
        .map(|c| c.0)
        .filter(|c| is_held(c.id.0))
        .collect()
}

/// The ids of the objects Bob's client was told were deleted since `mark`, in order.
fn all_deleted(net: &mut Net, mark: usize) -> Vec<u32> {
    got::<ItemDeleteObject>(net, "bb", "Bob", mark)
        .into_iter()
        .map(|d| d.id.0)
        .collect()
}

/// A staff held in the right hand in combat, of the files' staff.
fn staff() -> HeldItem {
    HeldItem {
        location: 1,
        placement: 1,
        setup: super::STAFF_SETUP,
        palette: None,
        subpalettes: Vec::new(),
        textures: Vec::new(),
        parts: Vec::new(),
        scale: None,
        translucency: None,
        name: "Ebon Staff".into(),
    }
}

/// The hub hands bb what `who` holds.
fn hand_held(net: &mut Net, who: &Address, items: Vec<HeldItem>) {
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Held {
            held: vec![Held {
                who: who.clone(),
                items,
            }],
        },
    );
    net.advance(0.1);
}

/// Divergence: V-phasing
///
/// What a phased character wields goes to the hub at once, after its look: where on the character
/// and how it is held, its setup and its name; and the other world's player is shown it in the
/// phantom's hand, an object of its own under an id of the block kept for held objects, parented to
/// the phantom, hidden from the interface and never falling. Put away, it goes as nothing held, and
/// the object is deleted.
#[test]
fn what_a_character_wields_is_shown_in_its_phantoms_hand_and_goes_when_put_away() {
    use empyrean_entity::enums::EquipMask;
    use empyrean_world::world_objects::creature_equipment;
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    net.advance(1.0);
    assert!(
        held_sent(&net, "aa", "Ann@aa", 0).is_empty(),
        "holding nothing, nothing is said of it"
    );
    let staff = new_object(&mut net, "aa", super::STAFF);
    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    let w = &mut net.world("aa").ts.world;
    assert!(creature_equipment::try_equip_object(
        w,
        ObjectGuid::new(ann().guid),
        staff,
        EquipMask::MeleeWeapon
    ));
    net.advance(0.1);
    let held = held_sent(&net, "aa", "Ann@aa", mark);
    let [h] = held.as_slice() else {
        panic!("what Ann holds goes at once: {held:?}");
    };
    let [item] = h.items.as_slice() else {
        panic!("the staff: {h:?}");
    };
    assert_eq!(
        (
            item.location,
            item.placement,
            item.setup,
            item.name.as_str()
        ),
        (1, 1, super::STAFF_SETUP, "Ebon Staff"),
        "in the right hand, in combat"
    );
    let shown = held_created(&mut net, "Bob", mb);
    let [c] = shown.as_slice() else {
        panic!("Bob is shown the staff: {shown:?}");
    };
    assert_eq!(
        c.physicsdesc.parent,
        Some((ObjectId(anns), 1)),
        "in Ann's right hand"
    );
    assert_eq!(c.physicsdesc.animframe_id, Some(1), "held in combat");
    assert_eq!(c.physicsdesc.setup_id, Some(super::STAFF_SETUP));
    assert_eq!(c.physicsdesc.state & GRAVITY, 0, "never falling");
    assert_eq!(
        c.physicsdesc.state & (ETHEREAL | IGNORE_COLLISIONS),
        ETHEREAL | IGNORE_COLLISIONS
    );
    assert_eq!(
        c.wdesc.bitfield & (STUCK | UI_HIDDEN),
        STUCK | UI_HIDDEN,
        "stuck, and hidden from the interface"
    );
    assert_eq!(c.wdesc.name, "Ebon Staff");
    let item_id = c.id.0;

    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    let w = &mut net.world("aa").ts.world;
    assert!(creature_equipment::try_dequip_object(w, ObjectGuid::new(ann().guid), staff).is_some());
    net.advance(0.1);
    let held = held_sent(&net, "aa", "Ann@aa", mark);
    assert!(
        held.len() == 1 && held[0].items.is_empty(),
        "nothing held: {held:?}"
    );
    assert_eq!(all_deleted(&mut net, mb), [item_id], "the staff goes");
}

/// Divergence: V-phasing
///
/// What a phantom holds changes by the place it is held: held another way, the object is moved
/// (`Item_ParentEvent`); its textures changed, its description (`Item_ObjDescEvent`); drawn as
/// another object (here at another scale), it is deleted and created again under a new id; the
/// same object at another place is moved there; put away, it is deleted; and an item this world's
/// files cannot draw is never shown.
#[test]
fn a_phantoms_held_items_change_place_by_place() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_held(&mut net, &z, vec![staff()]);
    let first = held_created(&mut net, "Bob", mb);
    let [c] = first.as_slice() else {
        panic!("the staff: {first:?}");
    };
    assert_eq!(c.physicsdesc.parent, Some((ObjectId(id), 1)));
    let item = c.id.0;

    let mb = net.mark("bb", "Bob");
    hand_held(
        &mut net,
        &z,
        vec![HeldItem {
            placement: 2,
            ..staff()
        }],
    );
    let parents = got::<ItemParentEvent>(&mut net, "bb", "Bob", mb);
    let [moved] = parents.as_slice() else {
        panic!("held another way: {parents:?}");
    };
    assert_eq!(
        (
            moved.creature.0,
            moved.item.0,
            moved.location,
            moved.placement_frame
        ),
        (id, item, 1, 2)
    );
    assert!(held_created(&mut net, "Bob", mb).is_empty());

    let mb = net.mark("bb", "Bob");
    let textured = HeldItem {
        placement: 2,
        textures: vec![TextureChange {
            part: 0,
            old: super::STAFF_TEXTURES[0],
            new: super::STAFF_TEXTURES[1],
        }],
        ..staff()
    };
    hand_held(&mut net, &z, vec![textured.clone()]);
    let descs = got::<ItemObjDescEvent>(&mut net, "bb", "Bob", mb);
    let [d] = descs.as_slice() else {
        panic!("its textures: {descs:?}");
    };
    assert_eq!(d.id.0, item);
    assert_eq!(d.objdesc.texture_changes.len(), 1);

    let mb = net.mark("bb", "Bob");
    let larger = HeldItem {
        scale: Some(1.5),
        ..textured.clone()
    };
    hand_held(&mut net, &z, vec![larger.clone()]);
    assert_eq!(all_deleted(&mut net, mb), [item], "deleted");
    let again = held_created(&mut net, "Bob", mb);
    let [c] = again.as_slice() else {
        panic!("and created again: {again:?}");
    };
    assert_ne!(c.id.0, item, "under a new id");
    assert_eq!(c.physicsdesc.object_scale, Some(1.5));
    let item = c.id.0;

    let mb = net.mark("bb", "Bob");
    hand_held(
        &mut net,
        &z,
        vec![HeldItem {
            location: 2,
            placement: 3,
            ..larger.clone()
        }],
    );
    let parents = got::<ItemParentEvent>(&mut net, "bb", "Bob", mb);
    let [moved] = parents.as_slice() else {
        panic!("moved to the left hand: {parents:?}");
    };
    assert_eq!(
        (moved.item.0, moved.location, moved.placement_frame),
        (item, 2, 3)
    );
    assert!(all_deleted(&mut net, mb).is_empty() && held_created(&mut net, "Bob", mb).is_empty());

    // Back to the right hand with another look: deleted, and created again.
    let mb = net.mark("bb", "Bob");
    hand_held(
        &mut net,
        &z,
        vec![HeldItem {
            textures: Vec::new(),
            ..larger
        }],
    );
    assert_eq!(
        all_deleted(&mut net, mb),
        [item],
        "another look is another object"
    );
    let again = held_created(&mut net, "Bob", mb);
    let [c] = again.as_slice() else {
        panic!("created again: {again:?}");
    };
    assert_eq!(c.physicsdesc.parent, Some((ObjectId(id), 1)));
    let item = c.id.0;

    let mb = net.mark("bb", "Bob");
    hand_held(&mut net, &z, Vec::new());
    assert_eq!(all_deleted(&mut net, mb), [item], "put away");

    let mb = net.mark("bb", "Bob");
    hand_held(
        &mut net,
        &z,
        vec![HeldItem {
            setup: 0x0200_7777,
            ..staff()
        }],
    );
    assert!(
        held_created(&mut net, "Bob", mb).is_empty(),
        "a setup bb's files lack is not shown"
    );
}

/// Divergence: V-phasing
///
/// A phantom's held items go before it (deleted first when it goes), come back with it when it is
/// created again (after it, its create naming them as its children), and are kept for it when they
/// are heard of before it is.
#[test]
fn a_phantoms_held_items_go_before_it_and_come_back_after_it() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    hand_held(&mut net, &z, vec![staff()]);

    // A new shape: deleted and created again, the staff with it.
    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Look {
            looks: vec![other_shape(&z, Some(1.2))],
        },
    );
    net.advance(0.1);
    let deletes = all_deleted(&mut net, mb);
    let [staff_id, phantom_id] = deletes.as_slice() else {
        panic!("the staff, then Zed: {deletes:?}");
    };
    assert_eq!(*phantom_id, id);
    assert!(is_held(*staff_id));
    let w = net.world("bb");
    let order: Vec<u32> = w.ts.received_raw(w.clients["Bob"])[mb..]
        .iter()
        .filter(|m| m.opcode == 0xF745)
        .map(|m| u32::from_le_bytes(m.body[..4].try_into().expect("an id")))
        .collect();
    let [again, new_staff] = order.as_slice() else {
        panic!("Zed, then the staff: {order:?}");
    };
    assert_eq!(*again, id);
    assert!(is_held(*new_staff) && new_staff != staff_id, "a new object");
    let recreated = created(&mut net, "bb", "Bob", mb);
    let children = recreated[0]
        .physicsdesc
        .children
        .clone()
        .expect("its children");
    assert_eq!(
        (children[0].child_id.0, children[0].location_id),
        (*new_staff, 1)
    );

    // Gone: the staff first.
    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase("bb", &PhaseMessage::Gone { who: vec![z] });
    net.advance(0.1);
    assert_eq!(all_deleted(&mut net, mb), [*new_staff, id]);

    // What it holds known before where it stands.
    let y = zed("Yan");
    let mb = net.mark("bb", "Bob");
    hand_look(&mut net, look_of(&y));
    hand_held(&mut net, &y, vec![staff()]);
    assert!(created(&mut net, "bb", "Bob", mb).is_empty(), "not yet");
    hand_state(&mut net, state_of(&y, 0x001D, 72.0, 110.0, 20.0));
    net.advance(0.5);
    let yan = created(&mut net, "bb", "Bob", mb);
    let held = held_created(&mut net, "Bob", mb);
    assert_eq!(
        (yan.len(), held.len()),
        (1, 1),
        "Yan with the staff: {yan:?} {held:?}"
    );
    assert_eq!(held[0].physicsdesc.parent, Some((ObjectId(yan[0].id.0), 1)));
}

/// Divergence: V-phasing
///
/// A player who comes to see a phantom is shown what it holds, after the phantom.
#[test]
fn a_player_who_comes_to_see_a_phantom_is_shown_what_it_holds() {
    let mut net = alone_with(&[bob(), cy()], |_| {});
    let (z, id) = zed_standing(&mut net);
    hand_held(&mut net, &z, vec![staff()]);
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    net.advance(0.5);
    let held = held_created(&mut net, "Cy", 0);
    let [c] = held.as_slice() else {
        panic!("Cy is shown the staff: {held:?}");
    };
    assert_eq!(c.physicsdesc.parent, Some((ObjectId(id), 1)));
}

/// Divergence: V-phasing
///
/// A request naming an item a phantom holds is refused as one naming the phantom, and examining it
/// is answered for the phantom, under the item's id.
/// Spec: world behaviour: examining an item a phantom holds is answered the same way, for the
/// phantom, under the item's id.
#[test]
fn a_request_naming_a_phantoms_held_item_is_told_it_is_on_another_world() {
    let mut net = alone(|_| {});
    let (z, _) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_held(&mut net, &z, vec![staff()]);
    let item = held_created(&mut net, "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("the staff");
    let mb = net.mark("bb", "Bob");
    let w = net.world("bb");
    let c = w.clients["Bob"];
    w.ts.send_game_action(
        c,
        &dereth_protocol::items::InventoryUseEvent {
            object: ObjectId(item),
        },
    );
    w.ts.send_game_action(
        c,
        &dereth_protocol::objects::ItemAppraise {
            target: ObjectId(item),
        },
    );
    net.advance(0.5);
    assert_eq!(
        Net::lines(&net.since("bb", "Bob", mb)),
        [phase::ON_ANOTHER_WORLD]
    );
    assert_eq!(
        events(&mut net, "bb", "Bob", mb, APPRAISAL).len(),
        1,
        "an appraisal"
    );
    let a = examine(&mut net, "bb", "Bob", item);
    assert_eq!(a.object, item, "under the item's id");
    assert_eq!(
        (a.success, a.creature, a.string(examined::PAGE_TITLE)),
        (1, false, Some("Zed")),
        "the phantom's page, titled with its character's name"
    );
}

/// What `who` of bb has selected: its selected target, the target its health queries name, and
/// whether `of`, a creature, counts it among those that have it selected.
fn selection(net: &mut Net, who: Seed, of: Seed) -> (Option<ObjectGuid>, Option<u32>, bool) {
    let w = &net.world("bb").ts.world;
    let g = ObjectGuid::new(who.guid);
    (
        empyrean_world::world_objects::player_tracking::selected_target(w, g),
        w.objects.get(g).and_then(|o| o.health_query_target()),
        w.objects
            .get(ObjectGuid::new(of.guid))
            .and_then(|o| o.creature.as_ref())
            .is_some_and(|c| c.creature.selected_targets.contains_key(&who.guid)),
    )
}

/// `who` on `slug` selects `id` (`Combat_QueryHealth`, `0x01BF`).
fn select(net: &mut Net, slug: &str, who: &str, id: u32) {
    let w = net.world(slug);
    let c = w.clients[who];
    w.ts.send_game_action(
        c,
        &dereth_protocol::combat::CombatQueryHealth {
            target: ObjectId(id),
        },
    );
    net.advance(0.5);
}

/// Divergence: V-phasing
///
/// Selecting a phantom lets go of the target selected before, as selecting anything the world
/// holds no creature for does: the player has nothing selected, and the creature it had selected
/// no longer counts it among those that have it selected (which it sends its health).
/// Spec: world behaviour: selecting a phantom lets go of whatever the player had selected before.
#[test]
fn selecting_a_phantom_lets_go_of_the_target_selected_before() {
    let mut net = alone_with(&[bob(), cy()], |_| {});
    net.enter("bb", cy());
    let (_, zeds) = zed_standing(&mut net);
    select(&mut net, "bb", "Bob", cy().guid);
    assert_eq!(
        selection(&mut net, bob(), cy()),
        (Some(ObjectGuid::new(cy().guid)), Some(cy().guid), true),
        "Bob selected Cy"
    );
    let mb = net.mark("bb", "Bob");
    select(&mut net, "bb", "Bob", zeds);
    assert_eq!(
        selection(&mut net, bob(), cy()),
        (None, None, false),
        "selecting Zed let go of Cy"
    );
    let health = events(&mut net, "bb", "Bob", mb, UPDATE_HEALTH);
    assert_eq!(health.len(), 1, "Zed's health alone");
    assert_eq!(health[0][..4], zeds.to_le_bytes());
}

// ---- between places --------------------------------------------------------------------------------

/// Divergence: V-phasing
///
/// A character put somewhere (a portal, a recall, a teleport: here an operator's, three steps on) is
/// gone from the other worlds at once, wherever that moment falls between its looks; nothing goes
/// of it while it is between places; and it is told of anew, look first, where it arrives, standing.
/// The other world's client sees it go, and come there as a new object, never walk or slide.
/// Spec: world behavior: who is seen: a character between places is seen nowhere.
#[test]
fn a_character_put_somewhere_is_gone_at_once_and_comes_anew_where_it_arrives() {
    let mut net = phased();
    net.advance(1.0);
    let g = ObjectGuid::new(ann().guid);
    for k in 0..5 {
        // Made afresh in another world no more often than every five seconds.
        net.advance(if k < 2 { 0.0 } else { 5.0 });
        let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
        move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
        net.advance(0.3);
        let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
        let w = &mut net.world("aa").ts.world;
        let mut to = w
            .objects
            .get(g)
            .and_then(empyrean_world::world_objects::world_object::WorldObject::location)
            .expect("where she stands");
        to.position_y += if k % 2 == 0 { 3.0 } else { -3.0 };
        player_location::teleport(w, g, &to, false);
        net.advance(0.05);
        let gone = |m: &PhaseMessage| matches!(m, PhaseMessage::Gone { who } if who[0].to_string() == "Ann@aa");
        assert!(
            net.phase_sent[mark..]
                .iter()
                .any(|(s, m)| s == "aa" && gone(m)),
            "teleport {k}: gone at once: {:?}",
            &net.phase_sent[mark..]
        );
        net.advance(2.0);
        assert!(
            states_sent(&net, "aa", "Ann@aa", mark).is_empty(),
            "nothing of her between places"
        );
        assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);

        let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
        player_location::on_teleport_complete(&mut net.world("aa").ts.world, g);
        // A twentieth of a second later than a whole number of looks, each time.
        net.advance(1.05);
        let first = net.phase_sent[mark..].iter().find(|(s, _)| s == "aa");
        assert!(
            matches!(first, Some((_, PhaseMessage::Look { looks })) if looks[0].who.to_string() == "Ann@aa"),
            "her look first: {first:?}"
        );
        let states = states_sent(&net, "aa", "Ann@aa", mark);
        let there = states.first().expect("then her state");
        assert!(
            (there.y - f64::from(to.position_y)).abs() < 1e-3,
            "where she was put"
        );
        assert!(
            there.grounded,
            "on the ground, though her client says nothing"
        );
        assert_eq!(there.motion.forward, None, "her walk is over");
        let come = created(&mut net, "bb", "Bob", mb);
        assert_eq!(come.len(), 1, "a new object: {come:?}");
        let at = come[0].physicsdesc.position.expect("where it stands");
        assert!((at.frame.origin.y - to.position_y).abs() < 1e-3);
        let (motions, places) = moves_of(&mut net, come[0].id.0, mb);
        assert!(
            places.is_empty() && !movement_types(&motions).iter().any(|t| *t != 0),
            "neither walked nor slid: {motions:?} {places:?}"
        );
    }
}

// ---- in a fight, and player-killers ---------------------------------------------------------------

/// `who` on `slug` asks for the combat mode `mode` (`Combat_ChangeCombatMode`, `0x0053`).
fn combat_mode(net: &mut Net, slug: &str, who: &str, mode: u32) {
    let w = net.world(slug);
    let id = w.clients[who];
    w.ts.send_game_action(
        id,
        &dereth_protocol::combat::CombatChangeCombatMode { combat_mode: mode },
    );
    net.advance(1.0);
}

const PEACE: u32 = 1;
const MELEE: u32 = 2;

/// Divergence: V-phasing
///
/// A player in a combat stance sees phantoms as any player does: it keeps those it was shown, is
/// shown one that comes into sight while it fights, and nothing changes when it returns to peace.
/// Spec: world behaviour: every character on the network is phased: it sees and hears phantoms.
#[test]
fn a_player_in_a_combat_stance_still_sees_phantoms() {
    use empyrean_entity::enums::CombatMode;
    use empyrean_world::world_objects::creature_combat;
    let mut net = alone(|_| {});
    let (_, zeds) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    combat_mode(&mut net, "bb", "Bob", MELEE);
    let fighting =
        creature_combat::combat_mode(&net.world("bb").ts.world, ObjectGuid::new(bob().guid));
    assert_eq!(fighting, CombatMode::Melee, "Bob fights");
    net.advance(2.0);
    assert!(
        deleted(&mut net, "bb", "Bob", mb).is_empty(),
        "Bob keeps Zed"
    );
    assert_eq!(phantom_of(&mut net, "bb", "Zed@cc"), Some(zeds));

    let yan = zed("Yan");
    hand(&mut net, &yan, state_of(&yan, 0x001D, 72.0, 112.0, 20.0));
    let shown: Vec<String> = created(&mut net, "bb", "Bob", mb)
        .into_iter()
        .map(|c| c.wdesc.name)
        .collect();
    assert_eq!(
        shown,
        ["Yan@cc"],
        "and is shown Yan, who comes while it fights"
    );

    let mb = net.mark("bb", "Bob");
    combat_mode(&mut net, "bb", "Bob", PEACE);
    net.advance(1.0);
    assert!(
        created(&mut net, "bb", "Bob", mb).is_empty()
            && deleted(&mut net, "bb", "Bob", mb).is_empty(),
        "back at peace, nothing changes"
    );
}

/// Divergence: V-phasing
///
/// A phantom standing still that a player is shown again when it phases again is created as it
/// was first shown, in the same motion.
#[test]
fn a_phantom_shown_again_when_its_player_phases_again_is_created_as_it_was_first() {
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let first = as_shown(&mut net, anns, 0);
    let mb = net.mark("bb", "Bob");
    net.say("bb", "Bob", "@dn phase off");
    net.advance(1.0);
    net.say("bb", "Bob", "@dn phase on");
    net.advance(1.0);
    let again = as_shown(&mut net, anns, mb);
    assert_eq!(
        opcodes_and_falls(&first),
        [(0xF745, Some(true))],
        "first shown"
    );
    assert_eq!(
        opcodes_and_falls(&again),
        [(0xF747, None), (0xF745, Some(true))],
        "gone while out of phasing, then shown again"
    );
    assert_eq!(
        stance_and_forward(&again[1]),
        stance_and_forward(&first[0]),
        "in the same motion"
    );
}

/// Divergence: V-phasing
///
/// A player-killer, and a player-killer lite, phases as any player does: each keeps seeing the
/// other world's phantom and being seen as one, and its states still go to the other world (here
/// as it draws its fists).
/// Spec: world behaviour: every character on the network is phased: it sees and hears phantoms,
/// and is seen and heard as one.
#[test]
fn a_player_killer_sees_and_is_seen() {
    use empyrean_entity::enums::{PlayerKillerStatus, PropertyInt};
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let bobs = phantom_of(&mut net, "aa", "Bob@bb").expect("Ann sees Bob");
    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    for (slug, who, status) in [
        ("aa", ann(), PlayerKillerStatus::PK),
        ("bb", bob(), PlayerKillerStatus::PKLite),
    ] {
        let w = &mut net.world(slug).ts.world;
        if let Some(o) = w.objects.get_mut(ObjectGuid::new(who.guid)) {
            o.set_property(PropertyInt::PlayerKillerStatus, status.0.cast_signed());
        }
    }
    net.advance(2.0);
    let mark = net.phase_sent.len();
    combat_mode(&mut net, "aa", "Ann", MELEE);
    net.advance(1.0);
    assert!(
        deleted(&mut net, "bb", "Bob", mb).is_empty()
            && deleted(&mut net, "aa", "Ann", ma).is_empty(),
        "neither phantom goes"
    );
    assert_eq!(
        phantom_of(&mut net, "bb", "Ann@aa"),
        Some(anns),
        "Bob sees Ann"
    );
    assert_eq!(
        phantom_of(&mut net, "aa", "Bob@bb"),
        Some(bobs),
        "Ann sees Bob"
    );
    assert!(
        !states_sent(&net, "aa", "Ann@aa", mark).is_empty(),
        "Ann's states go to the other world"
    );
}

// ---- jumps, effects, examine and local lines ---------------------------------------------------

/// The movement messages (`0xF74C`, `0xF74E`, `0xF748`) `slug`'s player was sent for `id` since
/// `mark`, as `(opcode, body)`.
fn movement_of(net: &mut Net, slug: &str, who: &str, id: u32, mark: usize) -> Vec<(u32, Vec<u8>)> {
    let w = net.world(slug);
    w.ts.received_raw(w.clients[who])[mark..]
        .iter()
        .filter(|m| [0xF74C, 0xF74E, 0xF748].contains(&m.opcode))
        .filter(|m| m.body.get(..4) == Some(&id.to_le_bytes()[..]))
        .map(|m| (m.opcode, m.body.clone()))
        .collect()
}

/// The `f32` at `at` of `body`.
fn f32_at(body: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(body[at..at + 4].try_into().expect("four bytes"))
}

/// Divergence: V-phasing
///
/// A character's jump reaches the other world as it left the ground: its state says it is in the
/// air and carries the velocity it left with, and the phantom's viewer is sent the phantom
/// standing still in its stance and then that velocity, so that its client flies it; nothing puts
/// it on the ground while it is in the air, and once it lands its motion and its place on the
/// ground follow.
#[test]
fn a_jump_reaches_the_other_world_and_the_phantom_flies_and_lands() {
    use dereth_protocol::movement::{JumpPack, MovementJump};
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    net.advance(1.0);
    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    let w = net.world("aa");
    let c = w.clients["Ann"];
    w.ts.send_game_action(
        c,
        &MovementJump(JumpPack {
            extent: 1.0,
            velocity: Vec3 {
                x: 0.0,
                y: 4.0,
                z: 6.0,
            },
            position: PositionWire {
                objcell_id: u32::from(HOME) << 16 | 0x15,
                frame: Frame {
                    origin: Vec3 {
                        x: 60.0,
                        y: 100.0,
                        z: 20.0,
                    },
                    orientation: Quat {
                        w: 1.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                },
            },
            timestamps: MoveTimestamps::default(),
        }),
    );
    net.advance(0.2);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let takeoff = states.first().expect("Ann's jump goes at once");
    assert!(!takeoff.grounded, "in the air");
    let jump = takeoff.jump.expect("with the velocity she left with");
    assert!(
        jump[0].abs() < 0.01 && (jump[1] - 4.0).abs() < 0.01 && (jump[2] - 6.0).abs() < 0.01,
        "{jump:?}"
    );
    let flown = movement_of(&mut net, "bb", "Bob", id, mb);
    let opcodes: Vec<u32> = flown.iter().map(|(o, _)| *o).collect();
    assert_eq!(
        opcodes,
        [0xF74C, 0xF74E, 0xF74C],
        "standing still in its stance, then the velocity, then its own motion for when it lands"
    );
    let still = dereth_protocol::read_body_padded::<MovementSetObjectMovement>(&flown[0].1)
        .expect("a motion")
        .decoded_movement()
        .expect("a movement")
        .body
        .interpreted
        .expect("a state");
    assert!(
        still
            .forward_command
            .is_none_or(|f| u32::from(f) == empyrean_entity::enums::MotionCommand::Ready.0 & 0xFFFF),
        "standing: {still:?}"
    );
    let v = &flown[1].1;
    assert_eq!(
        (f32_at(v, 4), f32_at(v, 8), f32_at(v, 12)),
        (0.0, 4.0, 6.0),
        "the velocity she left with"
    );

    // Back on the ground.
    walk_to(&mut net, "aa", "Ann", 60.0, 103.0);
    let after = movement_of(&mut net, "bb", "Bob", id, mb);
    let opcodes: Vec<u32> = after.iter().map(|(o, _)| *o).collect();
    let landed = opcodes
        .iter()
        .position(|&o| o == 0xF748)
        .expect("her place on the ground once she lands");
    assert_eq!(
        &opcodes[..landed],
        [0xF74C, 0xF74E, 0xF74C, 0xF74E, 0xF74C],
        "nothing on the ground while she is in the air, then no velocity and her motion: \
         {opcodes:x?}"
    );
    let stopped = &after[3].1;
    assert_eq!(
        (f32_at(stopped, 4), f32_at(stopped, 8), f32_at(stopped, 12)),
        (0.0, 0.0, 0.0),
        "the velocity it gained is gone"
    );
    let at = dereth_protocol::read_body_padded::<MovementPositionEvent>(&after[landed].1)
        .expect("a position");
    assert!(at.position.has_contact(), "on the ground");
    assert!(
        states_sent(&net, "aa", "Ann@aa", mark)
            .last()
            .is_some_and(|s| s.grounded),
        "her state says she stands again"
    );
}

/// Divergence: V-phasing
///
/// The effects and sounds a world plays on a character reach the other world with its state, at
/// once, and the phantom's viewer is sent each on the phantom, in order, at its intensity.
#[test]
fn the_effects_and_sounds_played_on_a_character_play_on_its_phantom() {
    use empyrean_entity::enums::{PlayScript, Sound};
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    net.advance(1.0);
    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    let w = &mut net.world("aa").ts.world;
    let g = ObjectGuid::new(ann().guid);
    empyrean_world::world_objects::world_object::play_particle_effect(
        w,
        g,
        PlayScript::LevelUp,
        g,
        0.5,
    );
    let sound =
        empyrean_world::network::game_messages::messages::game_message_sound::game_message_sound(
            g,
            Sound::Wound3,
            1.0,
        );
    empyrean_world::world_objects::world_object_networking::enqueue_broadcast(w, g, true, &[sound]);
    net.advance(0.2);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let s = states.first().expect("they go at once");
    assert_eq!(
        (s.effects.len(), s.effects[0].script, s.effects[0].intensity),
        (1, PlayScript::LevelUp.0, Some(0.5))
    );
    assert_eq!(
        (s.sounds.len(), s.sounds[0].sound, s.sounds[0].volume),
        (1, Sound::Wound3.0, None)
    );
    let w = net.world("bb");
    let played: Vec<(u32, u32)> = w.ts.received_raw(w.clients["Bob"])[mb..]
        .iter()
        .filter(|m| [0xF755, 0xF750].contains(&m.opcode))
        .filter(|m| m.body.get(..4) == Some(&id.to_le_bytes()[..]))
        .map(|m| {
            (
                m.opcode,
                u32::from_le_bytes(m.body[4..8].try_into().expect("a type")),
            )
        })
        .collect();
    assert_eq!(
        played,
        [(0xF755, PlayScript::LevelUp.0), (0xF750, Sound::Wound3.0)],
        "on Ann's phantom, in order"
    );
}

/// The string, int and data id properties of an appraisal, as its tables hold them.
struct Appraised {
    object: u32,
    success: u32,
    creature: bool,
    ints: Vec<(u32, i32)>,
    strings: Vec<(u32, String)>,
    dids: Vec<(u32, u32)>,
}

impl Appraised {
    fn string(&self, key: u32) -> Option<&str> {
        self.strings
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_str())
    }

    fn int(&self, key: u32) -> Option<i32> {
        self.ints.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    /// Its data ids, by key.
    fn data_ids(&self) -> std::collections::BTreeMap<u32, u32> {
        self.dids.iter().copied().collect()
    }
}

/// `who` on `slug` examines `id`, and the one appraisal its client is sent for it, with no line.
fn examine(net: &mut Net, slug: &str, who: &str, id: u32) -> Appraised {
    use dereth_protocol::objects::ItemSetAppraiseInfo;
    let mark = net.mark(slug, who);
    let w = net.world(slug);
    let c = w.clients[who];
    w.ts.send_game_action(
        c,
        &dereth_protocol::objects::ItemAppraise {
            target: ObjectId(id),
        },
    );
    net.advance(0.3);
    assert!(
        Net::lines(&net.since(slug, who, mark)).is_empty(),
        "no refusal"
    );
    let answers = events(net, slug, who, mark, APPRAISAL);
    let [answer] = answers.as_slice() else {
        panic!("one appraisal: {answers:?}");
    };
    let info =
        dereth_protocol::read_body_padded::<ItemSetAppraiseInfo>(answer).expect("an appraisal");
    let tables = info.profile.tables;
    Appraised {
        object: info.object.0,
        success: info.profile.success_flag,
        creature: info.profile.creature_profile.is_some(),
        ints: tables.ints.map(|t| t.entries).unwrap_or_default(),
        strings: tables.strings.map(|t| t.entries).unwrap_or_default(),
        dids: tables.dids.map(|t| t.entries).unwrap_or_default(),
    }
}

/// The properties an examined phantom's appraisal is read by: the item page's title and text, and
/// what its world shares.
mod examined {
    pub const LEVEL: u32 = 25;
    pub const GENDER: u32 = 113;
    pub const HERITAGE_NUMBER: u32 = 188;
    pub const HERITAGE: u32 = 4;
    pub const TITLE: u32 = 5;
    pub const TEXT: u32 = 15;
    pub const PAGE_TITLE: u32 = 52;
}

/// A woman's face, as a world keeps a character's: the textures of her eyes, nose and mouth and the
/// palettes of her eyes, hair and skin, ids of the final client's files.
fn her_face() -> Face {
    Face {
        eyes_texture: 0x0500_106C,
        nose_texture: 0x0500_1080,
        mouth_texture: 0x0500_10B5,
        eyes_palette: 0x0400_04AE,
        hair_palette: 0x0400_1FD8,
        skin_palette: 0x0400_02BA,
    }
}

/// The face's data ids an appraisal carries: 9, 10 and 11 the textures of the eyes, nose and mouth,
/// 15 the hair's palette, 16 the eyes' and 17 the skin's.
fn face_data_ids(f: Face) -> std::collections::BTreeMap<u32, u32> {
    [
        (9, f.eyes_texture),
        (10, f.nose_texture),
        (11, f.mouth_texture),
        (15, f.hair_palette),
        (16, f.eyes_palette),
        (17, f.skin_palette),
    ]
    .into_iter()
    .collect()
}

/// Gives `slug`'s character `s` the face `f` as the world keeps a character's, each of its data
/// ids but those `without` names.
fn give_face(net: &mut Net, slug: &str, s: Seed, f: Face, without: &[PropertyDataId]) {
    let w = &mut net.world(slug).ts.world;
    let o = w
        .objects
        .get_mut(ObjectGuid::new(s.guid))
        .expect("the character");
    for (p, v) in [
        (PropertyDataId::EyesTexture, f.eyes_texture),
        (PropertyDataId::NoseTexture, f.nose_texture),
        (PropertyDataId::MouthTexture, f.mouth_texture),
        (PropertyDataId::EyesPalette, f.eyes_palette),
        (PropertyDataId::HairPalette, f.hair_palette),
        (PropertyDataId::SkinPalette, f.skin_palette),
    ] {
        if !without.contains(&p) {
            o.set_property(p, v);
        }
    }
}

/// The details `slug` sent the hub of `who` from the `from`th phase message the hub was sent on.
fn details_sent(net: &Net, slug: &str, who: &str, from: usize) -> Vec<Details> {
    net.phase_sent[from..]
        .iter()
        .filter(|(s, _)| s == slug)
        .filter_map(|(_, m)| match m {
            PhaseMessage::Details { details } => Some(details.clone()),
            _ => None,
        })
        .flatten()
        .filter(|d| d.who.to_string() == who)
        .collect()
}

/// Divergence: V-phasing
///
/// Examining a phantom is answered under its stand-in id with an item's page: successful, with no
/// creature profile, titled with its character's name alone, its text two lines, that it is on
/// another world and its world's name. What its world shares goes where that page never looks:
/// its level and gender, and its heritage group by this world's name for it, never by its number.
/// Spec: world behaviour: examining a phantom is answered with an item's page titled with its
/// character's name, its text that it is on another world and its world's name.
#[test]
fn examining_a_phantom_shows_an_items_page_naming_its_world() {
    let mut net = phased();
    net.world("bb").ts.world.dats = super::fake_dats()
        .with_char_gen(empyrean_dat::fake::sample::char_gen())
        .build()
        .expect("fake dats");
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    assert!(
        net.phase_sent.iter().any(|(s, m)| s == "aa"
            && matches!(m, PhaseMessage::Details { details }
                if details[0].who.to_string() == "Ann@aa" && details[0].level == Some(1))),
        "aa shares Ann's details"
    );
    let a = examine(&mut net, "bb", "Bob", id);
    assert_eq!(a.object, id, "under its stand-in id");
    assert_eq!(
        (a.success, a.creature),
        (1, false),
        "successful, with no creature profile: an item's page"
    );
    assert_eq!(
        a.string(examined::PAGE_TITLE),
        Some("Ann"),
        "its name alone"
    );
    assert_eq!(
        a.string(examined::TEXT),
        Some("This player is on another world.\nWorld: AA"),
        "two lines: on another world, and its world's name"
    );
    assert_eq!(
        (a.int(examined::LEVEL), a.int(examined::GENDER)),
        (Some(1), Some(1)),
        "its level and gender, as shared"
    );
    assert_eq!(
        a.string(examined::HERITAGE),
        Some("Aluvian"),
        "its heritage group by this world's name for it"
    );
    assert_eq!(
        a.int(examined::HERITAGE_NUMBER),
        None,
        "never its heritage group's number, which an item's page reads as a requirement"
    );
    assert_eq!(a.string(examined::TITLE), None, "no title shared");
}

/// Divergence: V-phasing
///
/// An examined phantom's appraisal carries each thing its world shares only when its world shares
/// it: its title as the character's own once shared, and nothing but the page's title and text
/// while it shares nothing; a heritage group this world's files do not name is left out.
/// Spec: world behaviour: examining a phantom: its level, gender, heritage group and title, each
/// only when its world shares it.
#[test]
fn an_examined_phantom_carries_only_what_its_world_shares() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let a = examine(&mut net, "bb", "Bob", id);
    assert_eq!(
        (a.success, a.creature),
        (1, false),
        "an item's page, details or none"
    );
    assert_eq!(a.string(examined::PAGE_TITLE), Some("Zed"));
    assert_eq!(
        a.string(examined::TEXT),
        Some("This player is on another world.\nWorld: cc"),
        "a world the registry has no name for goes by its slug"
    );
    assert!(a.ints.is_empty(), "nothing shared: no numbers {:?}", a.ints);
    assert_eq!(a.strings.len(), 2, "nothing shared: {:?}", a.strings);
    assert!(a.dids.is_empty(), "nothing shared: no face {:?}", a.dids);

    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Details {
            details: vec![Details {
                who: z.clone(),
                level: Some(126),
                heritage: Some(1),
                gender: Some(2),
                title: Some("the Bloodletter".into()),
                face: None,
            }],
        },
    );
    net.advance(0.5);
    let a = examine(&mut net, "bb", "Bob", id);
    assert_eq!(
        a.string(examined::TITLE),
        Some("the Bloodletter"),
        "its title, as the character's own"
    );
    assert_eq!(
        (a.int(examined::LEVEL), a.int(examined::GENDER)),
        (Some(126), Some(2))
    );
    assert_eq!(
        (
            a.string(examined::HERITAGE),
            a.int(examined::HERITAGE_NUMBER)
        ),
        (None, None),
        "these files name no heritage group"
    );
    assert!(
        a.dids.is_empty(),
        "details from a world that sends no face: no face"
    );
}

/// Divergence: V-phasing
///
/// A phased character's face goes in what its world shares of it only once the world knows all
/// six of its textures and palettes.
/// Spec: link messages: phasing: a character's details: its face, sent only whole, when its world
/// knows all six.
#[test]
fn a_characters_face_is_shared_only_whole() {
    let mut net = super::two_worlds(false);
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    give_face(
        &mut net,
        "aa",
        ann(),
        her_face(),
        &[PropertyDataId::SkinPalette],
    );
    phasing(&mut net, "aa", |_| {});
    phasing(&mut net, "bb", |_| {});
    net.advance(3.0);
    let sent = details_sent(&net, "aa", "Ann@aa", 0);
    assert!(!sent.is_empty(), "aa shares Ann's details");
    assert!(
        sent.iter().all(|d| d.face.is_none()),
        "five of the six: no face {sent:?}"
    );
    let from = net.phase_sent.len();
    give_face(&mut net, "aa", ann(), her_face(), &[]);
    net.advance(11.0);
    assert_eq!(
        details_sent(&net, "aa", "Ann@aa", from)
            .last()
            .and_then(|d| d.face),
        Some(her_face()),
        "all six: her face, whole"
    );
}

/// Divergence: V-phasing
///
/// An examined phantom's appraisal carries the face its world shares, as the game keeps a
/// character's: data ids 9, 10 and 11 the textures of its eyes, nose and mouth, and 15, 16 and 17
/// the palettes of its hair, eyes and skin; for the phantom and for an item it holds alike, and
/// nothing else in the appraisal changes with it.
/// Spec: world behaviour: examining a phantom: its face as data ids 9, 10, 11, 15, 16 and 17,
/// which an item's page never reads, only when its world shares it.
#[test]
fn an_examined_phantom_carries_its_face_as_data_ids() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_held(&mut net, &z, vec![staff()]);
    let item = held_created(&mut net, "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("the staff");
    let shared = Details {
        who: z.clone(),
        level: Some(126),
        heritage: None,
        gender: Some(2),
        title: Some("the Bloodletter".into()),
        face: None,
    };
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Details {
            details: vec![shared.clone()],
        },
    );
    net.advance(0.5);
    let faceless = examine(&mut net, "bb", "Bob", id);
    assert!(faceless.dids.is_empty(), "no face shared, none carried");

    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Details {
            details: vec![Details {
                face: Some(her_face()),
                ..shared
            }],
        },
    );
    net.advance(0.5);
    let a = examine(&mut net, "bb", "Bob", id);
    assert_eq!(
        a.data_ids(),
        face_data_ids(her_face()),
        "its face, and nothing else"
    );
    assert_eq!(
        (a.success, a.creature, &a.ints, &a.strings),
        (
            faceless.success,
            faceless.creature,
            &faceless.ints,
            &faceless.strings
        ),
        "the rest of the appraisal as it was"
    );
    let held = examine(&mut net, "bb", "Bob", item);
    assert_eq!(held.object, item, "under the item's id");
    assert_eq!(
        held.data_ids(),
        face_data_ids(her_face()),
        "an item it holds carries its holder's face"
    );
}

/// The messages of `opcode` `who` on `slug` received since `mark`, as their bodies.
fn heard(net: &mut Net, slug: &str, who: &str, mark: usize, opcode: u32) -> Vec<Vec<u8>> {
    let w = net.world(slug);
    w.ts.received_raw(w.clients[who])[mark..]
        .iter()
        .filter(|m| m.opcode == opcode)
        .map(|m| m.body.clone())
        .collect()
}

const HEAR_SPEECH: u32 = 0x02BB;
const HEAR_EMOTE: u32 = 0x01E0;
const HEAR_SOUL_EMOTE: u32 = 0x01E2;

/// Divergence: V-phasing
///
/// What a phased character says aloud, and its emotes and soul emotes, reach the other world as
/// local lines, and its players near the phantom hear them from the phantom: its stand-in id and
/// address, as a player's speech, emote and soul emote; a player who fights still hears them. A
/// squelch of the character's world, its turning phasing off and its appearing offline each keep
/// its lines from the other world.
#[test]
fn a_phased_characters_local_lines_are_heard_from_its_phantom() {
    use dereth_protocol::comms::CommunicationHearSpeech;
    use empyrean_world::world_objects::player;
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let mark = net.phase_sent.len();
    let mb = net.mark("bb", "Bob");
    net.say("aa", "Ann", "evening all");
    net.advance(0.3);
    assert!(
        net.phase_sent[mark..].iter().any(|(s, m)| s == "aa"
            && matches!(m, PhaseMessage::Say { who, how: Speech::Say, text }
                if who.to_string() == "Ann@aa" && text == "evening all")),
        "{:?}",
        &net.phase_sent[mark..]
    );
    let speech = got::<CommunicationHearSpeech>(&mut net, "bb", "Bob", mb);
    let [line] = speech.as_slice() else {
        panic!("Bob hears one line: {speech:?}");
    };
    assert_eq!(
        (
            line.message.as_str(),
            line.sender_name.as_str(),
            line.sender_id,
            line.text_type
        ),
        ("evening all", "Ann@aa", ObjectId(id), 2),
        "from Ann's phantom, as speech"
    );

    let mb = net.mark("bb", "Bob");
    combat_mode(&mut net, "bb", "Bob", MELEE);
    let w = &mut net.world("aa").ts.world;
    let g = ObjectGuid::new(ann().guid);
    player::handle_action_emote(w, g, "waves");
    player::handle_action_soul_emote(w, g, "bows deeply");
    net.advance(0.5);
    let emote = heard(&mut net, "bb", "Bob", mb, HEAR_EMOTE);
    let soul = heard(&mut net, "bb", "Bob", mb, HEAR_SOUL_EMOTE);
    assert_eq!(
        (emote.len(), soul.len()),
        (1, 1),
        "an emote and a soul emote, heard while Bob fights"
    );
    assert_eq!(emote[0][..4], id.to_le_bytes(), "from Ann's phantom");
    assert_eq!(soul[0][..4], id.to_le_bytes());
    combat_mode(&mut net, "bb", "Bob", PEACE);

    // Kept from the other world.
    net.say("bb", "Bob", "@dn squelch aa");
    let mb = net.mark("bb", "Bob");
    net.say("aa", "Ann", "anyone there");
    assert!(
        heard(&mut net, "bb", "Bob", mb, HEAR_SPEECH).is_empty(),
        "Bob squelches aa"
    );
    net.say("bb", "Bob", "@dn unsquelch aa");
    net.advance(2.0);
    let w = &mut net.world("aa").ts.world;
    player_character::set_appear_offline(w, g, true);
    net.advance(2.0);
    let mark = net.phase_sent.len();
    net.say("aa", "Ann", "hidden");
    assert!(
        !net.phase_sent[mark..]
            .iter()
            .any(|(_, m)| matches!(m, PhaseMessage::Say { .. })),
        "appearing offline, Ann is not heard"
    );
    let w = &mut net.world("aa").ts.world;
    player_character::set_appear_offline(w, g, false);
    net.say("aa", "Ann", "@dn phase off");
    net.advance(2.0);
    let mark = net.phase_sent.len();
    net.say("aa", "Ann", "gone");
    assert!(
        !net.phase_sent[mark..]
            .iter()
            .any(|(_, m)| matches!(m, PhaseMessage::Say { .. })),
        "phasing off, Ann is not heard"
    );
}

/// Divergence: V-phasing
///
/// A local line of a phantom is heard by the players of this world whose clients hold it and who
/// stand within local hearing of it: by nobody farther off, though its client holds it still, and
/// by nobody who is not shown it (one who is shown as many nearer ones as the operator allows, say).
/// Spec: world behavior: hearing a phantom: a player never hears somebody they are not shown.
#[test]
fn a_phantoms_line_is_heard_by_who_is_shown_it_within_local_hearing() {
    let line = |who: &Address| PhaseMessage::Say {
        who: who.clone(),
        how: Speech::Emote,
        text: "waves".to_owned(),
    };
    let (near, far) = (zed("Near"), zed("Far"));
    // Far comes to (x, 110), in `cell`, by way of a place in Bob's sight.
    let hears = |most: usize, cell: u32, x: f64| {
        let mut net = alone(|p| p.most = most);
        hand(&mut net, &near, state_of(&near, 0x001D, 70.0, 110.0, 20.0));
        for (cell, x) in [(0x002D, 140.0), (cell, x)] {
            hand(&mut net, &far, state_of(&far, cell, x, 110.0, 20.0));
        }
        let held = phantom_of(&mut net, "bb", "Far@cc").is_some();
        let near_id = phantom_of(&mut net, "bb", "Near@cc").expect("Near is shown");
        let mb = net.mark("bb", "Bob");
        net.hub_hands_phase("bb", &line(&near));
        net.hub_hands_phase("bb", &line(&far));
        net.advance(0.3);
        let lines = heard(&mut net, "bb", "Bob", mb, HEAR_EMOTE);
        assert_eq!(lines[0][..4], near_id.to_le_bytes(), "Near is heard");
        (held, lines.len() == 2)
    };
    assert_eq!(hears(30, 0x002D, 141.0), (true, true), "81 m off");
    assert_eq!(hears(30, 0x003D, 170.0), (true, false), "110 m off");
    assert_eq!(hears(1, 0x002D, 141.0), (false, false), "not shown");
}

/// Divergence: V-phasing
///
/// A phantom in a dungeon is heard in its own block alone, however near somebody in the next one
/// stands whose client holds it still, as a player's words are.
/// Spec: world behavior: hearing a phantom: in a dungeon, its block.
#[test]
fn a_phantom_in_a_dungeon_is_heard_in_its_own_block_alone() {
    const WEST: u16 = HOME - 0x0100;
    // A closed room of the block to the west, near the edge Bob stands 60 m from.
    let closed = |block: u16, x: f32| dereth_physics::EnvCellGeometry {
        id: CellId(u32::from(block) << 16 | 0x0171),
        ..room(0x0171, [x, 90.0, 10.0], [x + 20.0, 110.0, 40.0], false, &[])
    };
    let hears = |block: u16, x: f32| {
        let mut net = alone_on(
            &[bob()],
            |_| {},
            |source| {
                for b in [HOME, WEST] {
                    source.add_flat_block(dereth_primitives::LandblockId(b), 10);
                }
                source.add_cell(closed(block, x));
            },
        );
        let z = zed("Zed");
        hand(&mut net, &z, state_of(&z, 0x0005, 4.0, 100.0, 20.0));
        // Down it goes, and Bob's client holds it for a while yet.
        let inside = PhaseState {
            cell: u32::from(block) << 16 | 0x0171,
            ..state_of(&z, 0x0171, f64::from(x) + 10.0, 100.0, 20.0)
        };
        hand_state(&mut net, inside);
        net.advance(0.5);
        assert!(phantom_of(&mut net, "bb", "Zed@cc").is_some(), "held yet");
        let mb = net.mark("bb", "Bob");
        net.hub_hands_phase(
            "bb",
            &PhaseMessage::Say {
                who: z,
                how: Speech::Say,
                text: "it is dark".to_owned(),
            },
        );
        net.advance(0.1);
        heard(&mut net, "bb", "Bob", mb, HEAR_SPEECH).len()
    };
    assert_eq!(hears(HOME, 10.0), 1, "40 m off, in his block");
    assert_eq!(hears(WEST, 172.0), 0, "70 m off, in the next");
}

/// Divergence: V-phasing
///
/// What an Olthoi player says aloud, and its emotes, go with the mark its own world puts after its
/// name, by which the client tells the words of its kind from others'; its soul emotes go plain, as
/// everybody understands those, and so does all another player says.
/// Spec: world behavior: hearing a phantom: an Olthoi player's words.
#[test]
fn an_olthoi_players_words_carry_the_mark_of_its_kind() {
    use dereth_protocol::comms::{
        CommunicationHearEmote, CommunicationHearSoulEmote, CommunicationHearSpeech,
    };
    let mut net = alone(|_| {});
    let names = |net: &mut Net, who: &Address, heritage: u8| {
        hand(net, who, state_of(who, 0x001D, 70.0, 110.0, 20.0));
        let details = Details {
            who: who.clone(),
            level: Some(50),
            heritage: Some(heritage),
            gender: None,
            title: None,
            face: None,
        };
        net.hub_hands_phase(
            "bb",
            &PhaseMessage::Details {
                details: vec![details],
            },
        );
        let mb = net.mark("bb", "Bob");
        for how in [Speech::Say, Speech::Emote, Speech::SoulEmote] {
            net.hub_hands_phase(
                "bb",
                &PhaseMessage::Say {
                    who: who.clone(),
                    how,
                    text: "clicks".to_owned(),
                },
            );
        }
        net.advance(0.1);
        let said = got::<CommunicationHearSpeech>(net, "bb", "Bob", mb);
        let emote = got::<CommunicationHearEmote>(net, "bb", "Bob", mb);
        let soul = got::<CommunicationHearSoulEmote>(net, "bb", "Bob", mb);
        [
            said[0].sender_name.clone(),
            emote[0].sender_name.clone(),
            soul[0].sender_name.clone(),
        ]
    };
    for heritage in [12, 13] {
        let z = zed(if heritage == 12 { "Zik" } else { "Zok" });
        let plain = z.to_string();
        let marked = format!("{plain}&");
        assert_eq!(
            names(&mut net, &z, heritage),
            [marked.clone(), marked, plain]
        );
    }
    let y = zed("Yan");
    assert_eq!(names(&mut net, &y, 1), ["Yan@cc"; 3]);
}

// ---- on the retail files' land ----------------------------------------------------------------

#[cfg(feature = "real-content")]
mod on_retail_land {
    use empyrean_entity::Position;

    use super::*;
    use crate::federation::Land;

    /// A spot on the flat roof of a house in the block, 10 m over the ground, and its height.
    const ROOF: (f32, f32) = (151.1, 134.7);
    const ROOF_Z: f32 = 76.0;
    /// The ground there, inside the house's room.
    const GROUND_Z: f32 = 66.0;
    /// The outdoor cell the spot is in.
    const CELL: u32 = 0x0036;

    fn on_roof(x: f32, y: f32) -> Position {
        Position::from_components(
            u32::from(HOME) << 16 | CELL,
            x,
            y,
            ROOF_Z,
            0.0,
            0.0,
            0.0,
            1.0,
            false,
        )
    }

    /// Ann on aa and Bob on bb, both on the network, both on the roof of the same house of their
    /// worlds, which both stand on the retail files' land; both worlds phase.
    fn on_the_roof() -> Net {
        let dats = crate::support::real_content_bot::real::dats();
        let (a, b) = (ann(), bob());
        let mut net = Net::on(
            &[
                ("aa", &[(a, on_roof(ROOF.0, ROOF.1))]),
                ("bb", &[(b, on_roof(ROOF.0 + 2.0, ROOF.1 - 3.0))]),
            ],
            &Land::Files(dats),
        );
        net.link("aa");
        net.link("bb");
        net.enter("aa", a);
        net.enter("bb", b);
        net.say("aa", "Ann", "@dn on");
        net.say("bb", "Bob", "@dn on");
        drawn(&mut net, "aa", a);
        drawn(&mut net, "bb", b);
        let w = &mut net.world("aa").ts.world;
        if let Some(o) = w.objects.get_mut(ObjectGuid::new(a.guid)) {
            o.set_property(PropertyDataId::PhysicsEffectTable, EFFECT_TABLE);
        }
        phasing(&mut net, "aa", |_| {});
        phasing(&mut net, "bb", |_| {});
        net
    }

    /// A table of physics effects of the retail files, which a character's effects play through.
    const EFFECT_TABLE: u32 = 0x3400_0004;

    /// Divergence: V-phasing
    ///
    /// A character standing on a house's roof is shown on the other world on the same roof, at
    /// the roof's height, where that world has the house too, with its own table of physics
    /// effects; one standing on the ground where that world has the house's room is not shown.
    #[test]
    fn a_character_on_a_roof_is_shown_on_the_roof_and_one_inside_a_house_here_is_not() {
        let mut net = on_the_roof();
        let mb = net.mark("bb", "Bob");
        net.advance(3.0);
        let shown = created(&mut net, "bb", "Bob", mb);
        let ann = shown
            .iter()
            .find(|c| c.wdesc.name == "Ann@aa")
            .expect("Bob sees Ann");
        assert_eq!(
            ann.physicsdesc.phstable_id,
            Some(EFFECT_TABLE),
            "her effects play through her own table"
        );
        let at = ann.physicsdesc.position.expect("where she stands");
        assert_eq!(at.objcell_id, u32::from(HOME) << 16 | CELL, "outdoors");
        assert!(
            (at.frame.origin.z - ROOF_Z).abs() < 0.05,
            "on the roof, at {}",
            at.frame.origin.z
        );

        let z = zed("Zed");
        let mb = net.mark("bb", "Bob");
        let mut inside = state_of(
            &z,
            CELL,
            f64::from(ROOF.0),
            f64::from(ROOF.1),
            f64::from(GROUND_Z),
        );
        inside.heading = 0.0;
        hand(&mut net, &z, inside);
        assert!(
            created(&mut net, "bb", "Bob", mb)
                .iter()
                .all(|c| c.wdesc.name != "Zed@cc"),
            "on the ground inside the house, Zed is not shown"
        );
    }
}
