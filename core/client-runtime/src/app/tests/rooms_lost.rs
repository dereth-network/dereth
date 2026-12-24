//! A creature over a floor that is not loaded falls out of the world, and is destroyed 25 s later
//! unless something puts it back first. A dungeon room's list can name the open room round a
//! bridge and not the bridge, which is a room of its own, so an arrival where the open room can be
//! seen brings the open room in with nothing under the creature. It falls to the bottom of the open
//! room and is then in no room at all. A position from the server puts it back, and so does the
//! player walking to where the floor is loaded, in time; a movement does not. Once it is destroyed,
//! the next message about it makes the client ask the server for it 20 s later, and the server's
//! answer brings it back.
//! Fixture: the retail dats' dungeons at landblocks 0x00D6 and 0x0165, a human for the creature; a
//! body built with no device, at 60 frames a second of a clock of its own; and, for the asking, a
//! server that is the test's own packets.

use dereth_client_net::client_session::SessionEvent;
use dereth_physics::LandSource as _;
use dereth_primitives::{CellId, LocalTime, ObjectId, Vec3};
use dereth_protocol::movement::{
    movement_type, position_flags, InterpretedMotionState, MovementBody, MovementBuffer,
    MovementPositionEvent, MovementSetObjectMovement, PositionPack,
};
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::{physicsdesc, Origin};
use dereth_protocol::Message;

use super::teleport_arrival::{
    create_at, logged_in, object_step, teleport_coming, teleport_to, through_the_tunnel, PLAYER,
};
use super::*;

const CREATURE: ObjectId = ObjectId(0x8000_0001);
/// What the creature holds in its hand.
const HELD: ObjectId = ObjectId(0x8000_0002);

/// A place where a creature stands over a floor that is a room of its own.
struct Place {
    /// The open room the creature is in, and its floor.
    open: u32,
    floor: u32,
    /// Where the server puts the creature: on that floor.
    stand: Vec3,
    /// Where the player stands in a room that lists the open room and not the floor.
    far: (u32, Vec3),
    /// Where he stands in a room that lists both.
    near: (u32, Vec3),
}

/// A bridge, 6 m over the floor of the hall it crosses.
const BRIDGE: Place = Place {
    open: 0x00D6_0214,
    floor: 0x00D6_0197,
    stand: Vec3::new(69.35, -182.08, 5.98),
    far: (0x00D6_01E0, Vec3::new(78.89, -175.56, 0.06)),
    near: (0x00D6_0212, Vec3::new(71.11, -171.11, 6.06)),
};

/// The mouth of a tunnel.
const TUNNEL: Place = Place {
    open: 0x0165_011B,
    floor: 0x0165_011C,
    stand: Vec3::new(20.0, -29.31, -11.995),
    far: (0x0165_0100, Vec3::new(40.0, -50.0, -23.94)),
    near: (0x0165_011B, Vec3::new(20.0, -33.0, -11.94)),
};
/// The room beside the tunnel's far one, which lists the same two rooms the same way.
const TUNNEL_FAR_TOO: (u32, Vec3) = (0x0165_0102, Vec3::new(40.0, -60.0, -23.94));

/// How long an object in no cell is kept.
const KEPT: f64 = 25.0;
/// Two frames, for a deadline read once a frame.
const SLACK: f64 = 2.0 / 60.0;

/// The creature as the server creates it: a human body, with weight, reporting its collisions.
fn creature(place: &Place) -> SessionEvent {
    create_at(CREATURE, 0x0200_0001, 0x0000_0408, place.open, place.stand)
}

/// An object the creature holds in its right hand, as the server creates it.
fn held_by_the_creature() -> SessionEvent {
    let mut p = ObjectCreatePayload {
        id: HELD,
        ..ObjectCreatePayload::default()
    };
    p.physicsdesc.bitfield |= physicsdesc::flags::SETUP | physicsdesc::flags::PARENT;
    p.physicsdesc.setup_id = Some(0x0200_0001);
    p.physicsdesc.parent = Some((CREATURE, 1));
    p.physicsdesc.timestamps.instance = 1;
    event(&ItemCreateObject(p))
}

/// `message` as the session hands it to the client.
fn event<M: Message>(message: &M) -> SessionEvent {
    SessionEvent::WorldObject {
        opcode: M::OPCODE,
        body: dereth_protocol::write_body(message).expect("the message encodes"),
    }
}

/// The server's word on where the creature is: on its floor, at position stamp `stamp`.
fn position(place: &Place, stamp: u16) -> SessionEvent {
    event(&MovementPositionEvent {
        id: CREATURE,
        position: PositionPack {
            flags: position_flags::IS_GROUNDED,
            origin: Origin {
                objcell_id: place.open,
                origin: dereth_protocol::types::Vec3 {
                    x: place.stand.x,
                    y: place.stand.y,
                    z: place.stand.z,
                },
            },
            orientation: dereth_protocol::types::Quat::default(),
            velocity: None,
            placement_id: None,
            instance_timestamp: 1,
            position_timestamp: stamp,
            teleport_timestamp: 0,
            force_position_timestamp: 0,
        },
    })
}

/// `Movement_SetObjectMovement 0xF74C`: the creature stands ready, at movement stamp `stamp`.
fn movement(stamp: u16) -> MovementSetObjectMovement {
    let buffer = MovementBuffer {
        movement_timestamp: stamp,
        server_control_timestamp: 0,
        autonomous: false,
        body: MovementBody {
            movement_type: movement_type::INVALID,
            interpreted: Some(InterpretedMotionState::default()),
            ..MovementBody::default()
        },
    };
    MovementSetObjectMovement {
        id: CREATURE,
        instance_sequence: 1,
        movement: MovementSetObjectMovement::encode_movement(&buffer).expect("encodes"),
    }
}

fn now(app: &App<NullShell>) -> f64 {
    app.timer.cur_time
}

fn character(app: &App<NullShell>) -> &crate::character::Character {
    app.world.as_ref().unwrap().character.as_ref().unwrap()
}

/// The room `id`'s body is in, and its place; `None` once it has no body.
fn body_of(app: &App<NullShell>, id: ObjectId) -> Option<(Option<CellId>, Vec3)> {
    let world = &character(app).world;
    let body = world.by_object_id(id).and_then(|h| world.get(h))?;
    Some((body.cell, body.position.frame.origin))
}

/// The creature's ([`body_of`]).
fn body(app: &App<NullShell>) -> Option<(Option<CellId>, Vec3)> {
    body_of(app, CREATURE)
}

/// Whether the client still holds `id`.
fn known(app: &App<NullShell>, id: ObjectId) -> bool {
    app.objects.world.physics(id).is_some() && app.objects.presence(id).is_some()
}

/// Whether the client holds the place's open room, and its floor.
fn loaded(app: &App<NullShell>, place: &Place) -> (bool, bool) {
    let held = |room| character(app).land().env_cell(CellId(room)).is_some();
    (held(place.open), held(place.floor))
}

fn run_until(app: &mut App<NullShell>, shell: &mut NullShell, time: f64) {
    while now(app) < time {
        assert!(app.frame(shell));
    }
}

/// A teleport of the player, up to the frame it lands on.
fn teleport(app: &mut App<NullShell>, shell: &mut NullShell, to: (u32, Vec3), stamp: u16) {
    object_step(app, shell, &teleport_coming());
    object_step(app, shell, &teleport_to(to.0, to.1, stamp));
    assert!(app.frame(shell));
}

/// The player's body set down in another room with no teleport, as walking there would leave it,
/// and the frames in which its rooms come in.
fn walk(app: &mut App<NullShell>, shell: &mut NullShell, to: (u32, Vec3)) {
    let character = app.world.as_mut().unwrap().character.as_mut().unwrap();
    let me = character
        .world
        .by_object_id(PLAYER)
        .expect("the player's body");
    let mut there = character.position();
    there.cell = CellId(to.0);
    there.frame.origin = to.1;
    assert!(character.world.set_position(me, &there));
    for _ in 0..3 {
        assert!(app.frame(shell));
    }
}

/// The creature, in the open room now, falls out of it within a second; when it did.
fn falls(app: &mut App<NullShell>, shell: &mut NullShell, place: &Place) -> f64 {
    let from = now(app);
    loop {
        assert!(app.frame(shell));
        let (cell, at) = body(app).expect("a body");
        if cell.is_none() {
            assert!(
                at.z < place.stand.z && at.z > place.stand.z - 1.0,
                "it fell out of the bottom of the open room: {at:?}"
            );
            assert!(app.objects.out_of_world(CREATURE), "so it is not drawn");
            return now(app);
        }
        assert!(now(app) < from + 1.0, "still in {cell:?} at {at:?}");
    }
}

/// The creature, in no room since `since`, stays so where it fell and is destroyed at 25 s, with
/// what it holds.
fn destroyed_at_25_s(app: &mut App<NullShell>, shell: &mut NullShell, since: f64) {
    let at = body(app).expect("a body").1;
    while now(app) < since + KEPT {
        assert!(known(app, CREATURE), "gone after {} s", now(app) - since);
        assert_eq!(body(app), Some((None, at)), "it moved");
        assert!(app.frame(shell));
    }
    run_until(app, shell, since + KEPT + SLACK);
    assert!(!known(app, CREATURE), "still held 25 s after it fell");
    assert_eq!(body(app), None, "its body is still there");
}

/// Logged in, the player where the open room is seen and its floor is not.
fn arrived_far(place: &Place) -> (App<NullShell>, NullShell) {
    let (mut app, mut shell) = logged_in();
    teleport(&mut app, &mut shell, place.far, 1);
    through_the_tunnel(&mut app, &mut shell);
    assert_eq!(loaded(&app, place), (true, false));
    (app, shell)
}

/// Logged in, the player near the creature, which has stood on its floor for two seconds.
fn arrived_near(place: &Place) -> (App<NullShell>, NullShell) {
    let (mut app, mut shell) = logged_in();
    teleport(&mut app, &mut shell, place.near, 1);
    through_the_tunnel(&mut app, &mut shell);
    object_step(&mut app, &mut shell, &creature(place));
    let until = now(&app) + 2.0;
    run_until(&mut app, &mut shell, until);
    assert_eq!(loaded(&app, place), (true, true));
    assert_eq!(body(&app).unwrap().0, Some(CellId(place.open)));
    (app, shell)
}

/// Behaviour: world.rooms.a-creature-over-a-floor-that-is-not-loaded-is-lost
///
/// **It falls to the bottom of the open room, is in no room from there, and is destroyed 25 s
/// later with what it holds.** So it is for a creature the client knew before the player's teleport
/// let its floor go, and for one the server first sends with the player already there.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_creature_over_a_floor_that_is_not_loaded_is_lost_and_destroyed_25_s_later() {
    for place in [&BRIDGE, &TUNNEL] {
        let (mut app, mut shell) = arrived_near(place);
        let (app, shell) = (&mut app, &mut shell);
        object_step(app, shell, &held_by_the_creature());
        teleport(app, shell, place.far, 2);
        assert_eq!(loaded(app, place), (true, false));
        let fell = falls(app, shell, place);
        assert!(known(app, HELD));
        destroyed_at_25_s(app, shell, fell);
        assert!(!known(app, HELD), "what it held is still there");

        let (mut app, mut shell) = arrived_far(place);
        let (app, shell) = (&mut app, &mut shell);
        object_step(app, shell, &creature(place));
        let fell = falls(app, shell, place);
        destroyed_at_25_s(app, shell, fell);
    }
}

/// Behaviour: world.rooms.a-creature-over-a-floor-that-is-not-loaded-is-lost
///
/// **A position from the server puts it back at the server's place; a movement doesn't, and
/// doesn't keep it.** Put back with its floor still not loaded, it falls again, and its 25 s begin
/// again.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_position_puts_a_lost_creature_back_and_a_movement_does_not() {
    let place = &BRIDGE;
    let (mut app, mut shell) = arrived_far(place);
    let (app, shell) = (&mut app, &mut shell);
    object_step(app, shell, &creature(place));
    let fell = falls(app, shell, place);
    run_until(app, shell, fell + 10.0);
    object_step(app, shell, &event(&movement(1)));
    destroyed_at_25_s(app, shell, fell);

    let (mut app, mut shell) = arrived_far(place);
    let (app, shell) = (&mut app, &mut shell);
    object_step(app, shell, &creature(place));
    let fell = falls(app, shell, place);
    run_until(app, shell, fell + 20.0);
    object_step(app, shell, &position(place, 1));
    assert!(app.frame(shell));
    let (cell, at) = body(app).unwrap();
    assert_eq!(cell, Some(CellId(place.open)), "a position puts it back");
    assert!(
        (at.z - place.stand.z).abs() < 0.05,
        "at the server's place: {at:?}"
    );
    let again = falls(app, shell, place);
    destroyed_at_25_s(app, shell, again);
}

/// Behaviour: world.rooms.a-creature-over-a-floor-that-is-not-loaded-is-lost
///
/// **The player's own walk puts it back in time where the rooms under it are loaded.** It comes
/// back where it left the open room, in the room below, and falls on to the floor of that one, 6 m
/// under the bridge it was sent to.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_player_walking_near_in_time_puts_a_lost_creature_back_in_the_room_below() {
    let place = &BRIDGE;
    let (mut app, mut shell) = arrived_far(place);
    let (app, shell) = (&mut app, &mut shell);
    object_step(app, shell, &creature(place));
    let fell = falls(app, shell, place);
    run_until(app, shell, fell + 15.0);
    walk(app, shell, place.near);
    assert_eq!(loaded(app, place), (true, true));
    let (cell, at) = body(app).unwrap();
    assert!(cell.is_some_and(|c| c.0 != place.open), "{cell:?} {at:?}");
    let until = now(app) + 2.0 * KEPT;
    run_until(app, shell, until);
    assert!(known(app, CREATURE), "it was destroyed all the same");
    let (still, on) = body(app).unwrap();
    assert_eq!(still, cell);
    assert!(on.z.abs() < 0.05, "on the hall's floor: {on:?}");
}

/// Behaviour: world.rooms.a-creature-over-a-floor-that-is-not-loaded-is-lost
///
/// **In every room the player enters the lost creature is tried again, and its 25 s begin
/// again.** So it is although that room doesn't list the creature's floor either.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_lost_creatures_25_s_begin_again_as_the_player_changes_rooms() {
    let place = &TUNNEL;
    let (mut app, mut shell) = arrived_far(place);
    let (app, shell) = (&mut app, &mut shell);
    object_step(app, shell, &creature(place));
    let fell = falls(app, shell, place);
    run_until(app, shell, fell + 15.0);
    let walked = now(app);
    walk(app, shell, TUNNEL_FAR_TOO);
    assert_eq!(loaded(app, place), (true, false));
    assert_eq!(body(app).unwrap().0, None);
    // The first object sync after the player's step, a frame on.
    destroyed_at_25_s(app, shell, walked + 1.0 / 60.0);
}

/// Behaviour: world.rooms.a-creature-over-a-floor-that-is-not-loaded-is-lost
///
/// **A creature standing on its floor stays when the player walks to where the floor is not
/// loaded.** It doesn't move, so nothing asks what is under it, there or on the way back.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_creature_at_rest_stays_when_the_player_walks_to_where_its_floor_is_not_loaded() {
    let place = &BRIDGE;
    let (mut app, mut shell) = arrived_near(place);
    let (app, shell) = (&mut app, &mut shell);
    let stood = body(app);
    walk(app, shell, place.far);
    assert_eq!(loaded(app, place), (true, false));
    let until = now(app) + 2.0 * KEPT;
    run_until(app, shell, until);
    assert_eq!(body(app), stood, "with its floor not loaded");
    walk(app, shell, place.near);
    assert_eq!(body(app), stood, "with its floor back");
}

/// Behaviour: world.placement.a-newer-position-is-applied-at-the-same-place
///
/// **A creature that has left the place the server gave it goes back when the server names that
/// place again.** So it does each time, and a position already applied is not applied again.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_creature_away_from_its_place_goes_back_when_the_server_names_it_again() {
    let place = &BRIDGE;
    let (mut app, mut shell) = arrived_near(place);
    let (app, shell) = (&mut app, &mut shell);
    let stood = body(app).unwrap().1;
    for stamp in [1, 2] {
        // A step along the bridge that the server knows nothing of.
        let world = &mut app
            .world
            .as_mut()
            .unwrap()
            .character
            .as_mut()
            .unwrap()
            .world;
        let creature = world.by_object_id(CREATURE).expect("a body");
        let mut aside = world.get(creature).unwrap().position;
        aside.frame.origin.y += 1.0;
        assert!(world.set_position(creature, &aside));
        let until = now(app) + 1.0;
        run_until(app, shell, until);
        let away = body(app).unwrap().1;
        assert!((away.y - stood.y - 1.0).abs() < 0.05, "it stays: {away:?}");

        object_step(app, shell, &position(place, stamp));
        let until = now(app) + 3.0;
        run_until(app, shell, until);
        let back = body(app).unwrap().1;
        assert!(
            (back.y - stood.y).abs() < 0.1,
            "at stamp {stamp} it is still at {back:?}, not {stood:?}"
        );
    }
}

/// Behaviour: world.rooms.a-player-who-falls-out-of-the-world-is-kept
///
/// **The player's own body, fallen out of every room that is loaded, stays where it left the last
/// one, and his object with it, however long it takes the server to move him: a teleport stands
/// him where it sends him.**
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_player_who_falls_out_of_the_world_is_kept_until_a_teleport_brings_him_back() {
    let place = &BRIDGE;
    let (mut app, mut shell) = arrived_far(place);
    let (app, shell) = (&mut app, &mut shell);
    // Under the floor of his room, falling.
    let character = app.world.as_mut().unwrap().character.as_mut().unwrap();
    let me = character.world.by_object_id(PLAYER).expect("a body");
    let clock = character.world.last_physics_time();
    let own = character.world.get_mut(me).expect("a body");
    own.position.frame.origin.z -= 30.0;
    own.transient_state.set_contact(false);
    own.set_on_walkable(false);
    own.set_velocity(Vec3::new(0.0, 0.0, -5.0), clock);
    let cell = |app: &App<NullShell>| body_of(app, PLAYER).expect("a body").0;
    let until = now(app) + 1.0;
    run_until(app, shell, until);
    assert_eq!(cell(app), None, "he is still in a room");
    let until = now(app) + 2.0 * KEPT;
    run_until(app, shell, until);
    assert_eq!(cell(app), None);
    assert!(known(app, PLAYER), "his object was destroyed");

    teleport(app, shell, place.near, 2);
    through_the_tunnel(app, shell);
    assert_eq!(cell(app), Some(CellId(place.near.0)), "he is back");
}

/// The server's end of the connection: its messages as packets, and what the client sent it.
struct Server {
    crypto: dereth_transport::CryptoSystem,
    sent: u32,
}

impl Server {
    const ADDRESS: &'static str = "127.0.0.1:19000";

    /// Connected to `app`, which is in the world already.
    fn connect(app: &mut App<NullShell>) -> Self {
        let mut net = crate::net::ClientNetwork::new(Self::ADDRESS, 7304, "lost", "unused", 0)
            .expect("a socket-free endpoint");
        net.session.transport.add_connection(
            0xB,
            0,
            1,
            0xDEAD_BEEF,
            0x1234_5678,
            Some(Self::ADDRESS.parse().expect("an address")),
        );
        assert!(app.attach_replay_network(net).is_ok());
        Self {
            crypto: dereth_transport::CryptoSystem::new(0xDEAD_BEEF),
            sent: 0,
        }
    }

    fn send<M: Message>(&mut self, app: &mut App<NullShell>, message: &M) {
        self.sent += 1;
        let mut packet = dereth_transport::OutPacket::new(dereth_transport::ProtoHeader {
            seq_id: self.sent + 1,
            rec_id: 0xB,
            interval: 0x100,
            iteration: 1,
            ..Default::default()
        });
        packet
            .add_fragment(dereth_transport::Fragment::new(
                dereth_transport::FragmentHeader {
                    blob_id_low: self.sent,
                    blob_id_high: 0x8000_0000,
                    num_frags: 1,
                    blob_frag_size: 0,
                    blob_num: 0,
                    queue_id: 10,
                },
                dereth_protocol::write_blob(message).expect("the message encodes"),
            ))
            .expect("one fragment");
        let raw = packet
            .serialize(Some(self.crypto.next()))
            .expect("a packet");
        let at = LocalTime(now(app));
        app.replay_network_mut()
            .expect("the endpoint")
            .session
            .transport
            .feed(&raw, None, at)
            .expect("the client takes it");
    }

    /// The objects the client has asked for (`0xF6EA`) since the last call.
    fn asked(app: &mut App<NullShell>) -> Vec<ObjectId> {
        app.replay_network_mut()
            .expect("the endpoint")
            .take_outgoing()
            .into_iter()
            .filter_map(|(raw, _)| dereth_transport::wire::ParsedPacket::parse(&raw).ok())
            .flat_map(|packet| packet.fragments.into_iter())
            .filter(|f| f.payload.get(..4) == Some([0xEA, 0xF6, 0, 0].as_slice()))
            .map(|f| {
                ObjectId(u32::from_le_bytes(
                    f.payload[4..8].try_into().expect("an id"),
                ))
            })
            .collect()
    }
}

/// Behaviour: world.rooms.a-destroyed-creature-is-asked-for-when-the-server-speaks-of-it
///
/// **The client says nothing of a creature it has destroyed until the server speaks of it; 20 s
/// after that it asks for it, once, and the server's answer brings it back.**
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_destroyed_creature_is_asked_for_20_s_after_the_next_message_about_it() {
    let place = &BRIDGE;
    let (mut app, mut shell) = arrived_far(place);
    let (app, shell) = (&mut app, &mut shell);
    let mut server = Server::connect(app);
    let SessionEvent::WorldObject { body: created, .. } = creature(place) else {
        unreachable!("a create")
    };
    let created = ItemCreateObject::read(&mut dereth_protocol::Reader::new(&created))
        .expect("the create decodes");
    server.send(app, &created);
    let until = now(app) + 1.0;
    run_until(app, shell, until);
    assert_eq!(body(app).expect("a body").0, None, "it fell");
    run_until(app, shell, until + KEPT + 5.0);
    assert!(!known(app, CREATURE), "it is destroyed");
    assert_eq!(Server::asked(app), [], "asked for with nothing said of it");

    server.send(app, &movement(1));
    let spoken = now(app);
    let mut asked = Vec::new();
    while now(app) < spoken + 24.0 {
        assert!(app.frame(shell));
        asked.extend(Server::asked(app).into_iter().map(|id| (id, now(app))));
    }
    let [(CREATURE, at)] = asked[..] else {
        panic!("asked for {asked:?}, spoken of at {spoken}")
    };
    assert!(
        at > spoken + 20.0 && at < spoken + 20.0 + 5.0 * SLACK,
        "asked {} s after it was spoken of",
        at - spoken
    );
    assert!(
        !known(app, CREATURE),
        "nothing but the server's answer brings it back"
    );

    walk(app, shell, place.near);
    server.send(app, &created);
    let until = now(app) + 1.0;
    run_until(app, shell, until);
    assert_eq!(
        body(app).expect("a body").0,
        Some(CellId(place.open)),
        "it is back on its floor"
    );
    let until = now(app) + 2.0 * KEPT;
    run_until(app, shell, until);
    assert!(known(app, CREATURE));
    assert_eq!(Server::asked(app), [], "it is asked for no more");
}
