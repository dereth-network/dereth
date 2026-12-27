//! Behaviour: none (what the travel is told stands in the world, gathered from the objects)
//!
//! What the frame gathers for the travel from the objects the server put in the world: the
//! portals, with the body each is drawn and collides as; the obstacles a walk goes round (doors,
//! open or shut, creatures and solid bodies, never something ethereal or the player); and, in a
//! Training Academy, the person who sends a character on for a token handed back.
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4), a body built with no device.

use dereth_client_net::client_session::SessionEvent;
use dereth_navigation::{DoorState, ObstacleKind};
use dereth_primitives::ObjectId;
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::{physicsdesc, PositionWire};
use dereth_protocol::Opcode;

use super::teleport_arrival::{logged_in, object_step, HOME};
use crate::travel::feed;

/// The description flags of a door and a portal, and the item type of a creature.
const DOOR: u32 = 0x0000_1000;
const PORTAL: u32 = 0x0004_0000;
const CREATURE: u32 = 0x0000_0010;
/// The physics states of a body nothing stops, and of one nothing collides with.
const ETHEREAL: u32 = 0x4;
const IGNORE_COLLISIONS: u32 = 0x10;
/// The body every object here is drawn as.
const SETUP: u32 = 0x0200_0001;

/// What an object here is.
struct Made {
    id: u32,
    name: &'static str,
    bitfield: u32,
    obj_type: u32,
    state: u32,
    scale: Option<f32>,
    x: f32,
}

/// `Item_CreateObject 0xF745` for `m`, standing in the player's cell.
fn create(m: &Made) -> SessionEvent {
    let mut p = ObjectCreatePayload {
        id: ObjectId(m.id),
        ..ObjectCreatePayload::default()
    };
    p.physicsdesc.bitfield |= physicsdesc::flags::SETUP | physicsdesc::flags::POSITION;
    p.physicsdesc.setup_id = Some(SETUP);
    p.physicsdesc.state = m.state;
    if let Some(s) = m.scale {
        p.physicsdesc.bitfield |= physicsdesc::flags::OBJSCALE;
        p.physicsdesc.object_scale = Some(s);
    }
    p.physicsdesc.position = Some(PositionWire {
        objcell_id: HOME,
        frame: dereth_protocol::types::Frame {
            origin: dereth_protocol::types::Vec3 {
                x: m.x,
                y: 90.0,
                z: 0.0,
            },
            orientation: dereth_protocol::types::Quat::default(),
        },
    });
    p.physicsdesc.timestamps.instance = 1;
    p.wdesc.name = m.name.to_owned();
    p.wdesc.bitfield = m.bitfield;
    p.wdesc.obj_type = m.obj_type;
    p.wdesc.wcid = 1000 + m.id;
    // The ghost says it cannot be used, as a pressure plate does.
    if m.name == "Ghost" {
        p.wdesc.header |= dereth_protocol::types::weeniedesc::header::USEABILITY;
        p.wdesc.useability = Some(1);
    }
    let body = dereth_protocol::write_blob(&ItemCreateObject(p)).expect("the create encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::ITEM_CREATE_OBJECT,
        body: body[4..].to_vec(),
    }
}

/// The portals, the obstacles and the Academy's exit person, as the frame gathers them for the
/// travel from what the server put in the world.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_travel_is_told_the_portals_obstacles_and_hand_backs_standing_in_the_world() {
    let (mut app, mut shell) = logged_in();
    app.playable_at = Some(app.timer.local_time);
    let made = [
        Made {
            id: 0x7000_0001,
            name: "Portal to Somewhere",
            bitfield: PORTAL,
            obj_type: 0,
            state: IGNORE_COLLISIONS,
            scale: Some(1.5),
            x: 80.0,
        },
        Made {
            id: 0x7000_0002,
            name: "Open Door",
            bitfield: DOOR,
            obj_type: 0,
            state: ETHEREAL,
            scale: None,
            x: 84.0,
        },
        Made {
            id: 0x7000_0003,
            name: "Shut Door",
            bitfield: DOOR,
            obj_type: 0,
            state: 0,
            scale: None,
            x: 88.0,
        },
        Made {
            id: 0x7000_0004,
            name: "Drudge",
            bitfield: 0,
            obj_type: CREATURE,
            state: 0,
            scale: None,
            x: 92.0,
        },
        Made {
            id: 0x7000_0005,
            name: "Barrel",
            bitfield: 0,
            obj_type: 0x80,
            state: 0,
            scale: Some(2.0),
            x: 100.0,
        },
        Made {
            id: 0x7000_0006,
            name: "Ghost",
            bitfield: 0,
            obj_type: 0x80,
            state: ETHEREAL,
            scale: None,
            x: 104.0,
        },
        Made {
            id: 0x7000_0007,
            name: "Jonathan",
            bitfield: 0,
            obj_type: CREATURE,
            state: 0,
            scale: None,
            x: 108.0,
        },
    ];
    for m in &made {
        object_step(&mut app, &mut shell, &create(m));
    }
    for _ in 0..5 {
        assert!(app.frame(&mut shell));
    }
    let world = &app.objects.world;
    let character = app.world.as_ref().and_then(|w| w.character.as_ref());
    let block = |cell: dereth_primitives::CellId| cell.0 >> 16;

    let portals = character.map_or_else(Vec::new, |c| feed::portals(world, c));
    assert_eq!(portals.len(), 1, "{portals:?}");
    let p = &portals[0];
    assert_eq!(p.id, ObjectId(0x7000_0001));
    assert_eq!(p.sighting.name, "Portal to Somewhere");
    assert_eq!(p.sighting.wcid, Some(1000 + 0x7000_0001));
    assert_eq!(block(p.sighting.position.cell), HOME >> 16);
    assert!((p.sighting.position.frame.origin.x - 80.0).abs() < 0.5);
    assert_eq!(
        p.sighting.shape,
        Some(dereth_navigation::PortalShape {
            setup: SETUP,
            scale: 1.5,
            touches: false,
        })
    );

    let c = character.expect("the character");
    let mut obstacles: Vec<(u32, ObstacleKind, String, f32, f32, usize)> =
        feed::obstacles(world, c)
            .into_iter()
            .map(|o| {
                (
                    o.obstacle.id.0,
                    o.obstacle.kind,
                    o.name,
                    o.obstacle.position.frame.origin.x,
                    o.obstacle.scale,
                    o.obstacle.setup.spheres.len(),
                )
            })
            .collect();
    obstacles.sort_by_key(|o| o.0);
    let kinds: Vec<(u32, ObstacleKind, &str)> = obstacles
        .iter()
        .map(|o| (o.0 & 0xFF, o.1, o.2.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            (1, ObstacleKind::Portal, "Portal to Somewhere"),
            (2, ObstacleKind::Door(DoorState::Open), "Open Door"),
            (3, ObstacleKind::Door(DoorState::Closed), "Shut Door"),
            (4, ObstacleKind::Creature, "Drudge"),
            (5, ObstacleKind::Solid, "Barrel"),
            (7, ObstacleKind::Creature, "Jonathan"),
        ]
    );
    for (o, m) in obstacles
        .iter()
        .zip(made.iter().filter(|m| m.name != "Ghost"))
    {
        assert!(
            (o.3 - m.x).abs() < 0.5,
            "{} stands where it was put: {}",
            m.name,
            o.3
        );
        assert!(
            (o.4 - m.scale.unwrap_or(1.0)).abs() < 1e-6,
            "{}'s scale",
            m.name
        );
        assert!(o.5 > 0, "{}'s body is its setup's", m.name);
    }

    // Levers are looked for among everything there, what a walk passes through as well.
    let things = feed::things(world, c);
    for m in &made {
        let seen = things.iter().find(|t| t.id.0 == m.id);
        let seen = seen.unwrap_or_else(|| panic!("{} is among them", m.name));
        assert_eq!(seen.wcid, 1000 + m.id, "{}'s class", m.name);
        assert!((seen.position.frame.origin.x - m.x).abs() < 0.5);
        assert_eq!(seen.useable, m.name != "Ghost", "{}", m.name);
    }

    // Jonathan sends a character on only in an Academy.
    assert!(feed::hand_backs(world, &c.position(), c, &[]).is_empty());
    let hand_backs = feed::hand_backs(world, &c.position(), c, &[(HOME >> 16) as u16]);
    assert_eq!(hand_backs.len(), 1, "{hand_backs:?}");
    assert_eq!(hand_backs[0].object, ObjectId(0x7000_0007));
    assert_eq!(hand_backs[0].token, "Academy Exit Token");
    assert!((hand_backs[0].at.frame.origin.x - 108.0).abs() < 0.5);
}
