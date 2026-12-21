//! Behaviour: none (the client's own record of a world's places, learned as it plays)
//!
//! What the frame's learning of the world's places takes from the objects the server puts in the
//! world: a lifestone and a person standing in it are learned where they stand, for the world the
//! client is in; the player and anything else are not; and something already looked at is not
//! learned again.
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4), a body built with no device.

use dereth_client_net::client_session::SessionEvent;
use dereth_navigation::{EdgeSource, PlaceKind};
use dereth_primitives::{ObjectId, Vec3};
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::{physicsdesc, PositionWire};
use dereth_protocol::Opcode;

use super::teleport_arrival::{logged_in, object_step, HOME};

/// The description flag of a lifestone, and the item type of a creature.
const LIFESTONE: u32 = 0x0000_4000;
const CREATURE: u32 = 0x0000_0010;

/// `Item_CreateObject 0xF745` for `id`, named `name`, of description flags `bitfield` and item type
/// `obj_type`, standing at `origin` in the player's cell.
fn create(id: u32, name: &str, bitfield: u32, obj_type: u32, origin: Vec3) -> SessionEvent {
    let mut p = ObjectCreatePayload {
        id: ObjectId(id),
        ..ObjectCreatePayload::default()
    };
    p.physicsdesc.bitfield |= physicsdesc::flags::SETUP | physicsdesc::flags::POSITION;
    p.physicsdesc.setup_id = Some(0x0200_0001);
    p.physicsdesc.position = Some(PositionWire {
        objcell_id: HOME,
        frame: dereth_protocol::types::Frame {
            origin: dereth_protocol::types::Vec3 {
                x: origin.x,
                y: origin.y,
                z: origin.z,
            },
            orientation: dereth_protocol::types::Quat::default(),
        },
    });
    p.physicsdesc.timestamps.instance = 1;
    p.wdesc.name = name.to_owned();
    p.wdesc.bitfield = bitfield;
    p.wdesc.obj_type = obj_type;
    p.wdesc.wcid = 509;
    let body = dereth_protocol::write_blob(&ItemCreateObject(p)).expect("the create encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::ITEM_CREATE_OBJECT,
        body: body[4..].to_vec(),
    }
}

/// A lifestone and a person the server puts in the world are learned, each once, in the block they
/// stand in, for the world the client is in; an item lying there is not.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_lifestone_and_a_person_standing_in_the_world_are_learned_where_they_stand() {
    let (mut app, mut shell) = logged_in();
    app.host_state.world_name = Some("Pins".to_owned());
    // Playable, as the session makes it once the world is entered.
    app.playable_at = Some(app.timer.local_time);
    object_step(
        &mut app,
        &mut shell,
        &create(
            0x7000_0001,
            "Life Stone",
            LIFESTONE,
            0,
            Vec3::new(100.0, 96.0, 0.0),
        ),
    );
    object_step(
        &mut app,
        &mut shell,
        &create(
            0x7000_0002,
            "Ulgrim the Unpleasant",
            0,
            CREATURE,
            Vec3::new(92.0, 96.0, 0.0),
        ),
    );
    object_step(
        &mut app,
        &mut shell,
        &create(
            0x7000_0003,
            "Pyreal Scarab",
            0,
            0x80,
            Vec3::new(96.0, 100.0, 0.0),
        ),
    );
    for _ in 0..30 {
        assert!(app.frame(&mut shell));
    }
    let store = app.travel.places();
    assert!(store.world.starts_with("Pins@"), "{}", store.world);
    let learned: Vec<(PlaceKind, &str, u32, EdgeSource)> = store
        .places()
        .iter()
        .map(|p| (p.kind, p.name.as_str(), p.at.cell.0 >> 16, p.source))
        .collect();
    assert!(
        learned.contains(&(
            PlaceKind::Lifestone,
            "Life Stone",
            HOME >> 16,
            EdgeSource::Learned
        )),
        "{learned:?}"
    );
    assert!(
        learned.contains(&(
            PlaceKind::Npc,
            "Ulgrim the Unpleasant",
            HOME >> 16,
            EdgeSource::Learned
        )),
        "{learned:?}"
    );
    assert!(
        !learned.iter().any(|l| l.1 == "Pyreal Scarab"),
        "{learned:?}"
    );
    let count = store.places().len();
    for _ in 0..30 {
        assert!(app.frame(&mut shell));
    }
    assert_eq!(app.travel.places().places().len(), count, "learned once");
}

/// Behaviour: plugins.nav.a-characters-recalls-are-learned-where-they-land
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn using_a_lifestone_in_the_interaction_step_teaches_the_recall_when_the_stone_answers() {
    use dereth_client_contract::UiRequest;
    use dereth_client_model::Request;
    use dereth_navigation::Recall;

    let (mut app, mut shell) = logged_in();
    app.host_state.world_name = Some("Sanctuary".to_owned());
    app.playable_at = Some(app.timer.local_time);
    let id = ObjectId(0x7000_0060);
    let at = app
        .world
        .as_ref()
        .unwrap()
        .character
        .as_ref()
        .unwrap()
        .position();
    let mut origin = at.frame.origin;
    origin.x += 1.5;
    object_step(
        &mut app,
        &mut shell,
        &create(id.0, "Life Stone", LIFESTONE, 0, origin),
    );
    assert!(app.frame(&mut shell));
    let stone = app.objects.world.weenie_mut(id).unwrap();
    stone.pwd.useability = Some(dereth_client_model::weenie::item_useable::REMOTE);
    stone.pwd.bitfield |= dereth_rules::weenie::bitfield::STUCK;
    app.interaction.queue(vec![], vec![UiRequest::Use(id)]);
    assert!(app.frame(&mut shell));
    assert!(app
        .interaction
        .last_sent
        .iter()
        .any(|r| matches!(r, Request::UseEvent(u) if u.object == id)));
    // The animation can span many frames. Only the server's answer
    // at the stone confirms where this recall will land.
    for _ in 0..30 {
        assert!(app.frame(&mut shell));
    }
    let at = app
        .world
        .as_ref()
        .unwrap()
        .character
        .as_ref()
        .unwrap()
        .position();
    assert_eq!(
        app.travel
            .store()
            .recall_destination("Tester", Recall::Lifestone),
        None
    );
    app.travel.server_lines(
        &[(7, "Your spirit is attuned.")],
        Some(&at),
        app.timer.cur_time,
        "Tester",
    );
    assert_eq!(
        app.travel
            .store()
            .recall_destination("Tester", Recall::Lifestone),
        Some(at)
    );
}
