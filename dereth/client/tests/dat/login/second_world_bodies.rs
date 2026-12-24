//! What names a body in one physics world names nothing in the next: the world is let go when the
//! player logs off and built again when a data patch arrives, and its bodies' places are taken by
//! others.
//!
//! Fixture: the retail dats and the recorded player standing on real terrain in a device-free
//! `App`, with doors the server puts beside the player.

use crate::common::sim_app;

use dereth_client::app::App;
use dereth_client_net::client_session::SessionEvent;
use dereth_client_runtime::scene::SceneConfig;
use dereth_primitives::{LocalTime, ObjectId};
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::physicsdesc::flags;
use dereth_protocol::types::PublicWeenieDesc;
use dereth_protocol::types::{Frame, ObjDesc, PhysicsDesc, PositionWire, Quat, Vec3};
use dereth_protocol::Opcode;
use dereth_world_data::landblock::DEFAULT_LANDBLOCK;

/// A door's setup record.
const DOOR: u32 = 0x0200_024F;
const DOORS: u32 = 12;

fn doors() -> impl Iterator<Item = ObjectId> {
    (0..DOORS).map(|n| ObjectId(0x7000_0100 + n))
}

/// The server puts the doors in a row beside the player.
fn send_doors(app: &mut App) {
    let here = sim_app::position(app);
    for (n, id) in doors().enumerate() {
        #[allow(clippy::cast_precision_loss)] // a dozen
        let along = 3.0 + n as f32;
        let create = ItemCreateObject(ObjectCreatePayload {
            id,
            objdesc: ObjDesc::default(),
            physicsdesc: PhysicsDesc {
                bitfield: flags::POSITION | flags::SETUP,
                setup_id: Some(DOOR),
                position: Some(PositionWire {
                    objcell_id: here.cell.0,
                    frame: Frame {
                        origin: Vec3 {
                            x: here.frame.origin.x,
                            y: here.frame.origin.y + along,
                            z: here.frame.origin.z,
                        },
                        orientation: Quat {
                            w: 1.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        },
                    },
                }),
                ..PhysicsDesc::default()
            },
            wdesc: PublicWeenieDesc {
                name: "Door".into(),
                ..PublicWeenieDesc::default()
            },
        });
        app.probe_mut().objects_mut().apply_event(
            &SessionEvent::WorldObject {
                opcode: Opcode::ITEM_CREATE_OBJECT,
                body: dereth_protocol::write_body(&create).expect("a door"),
            },
            LocalTime(2.0),
        );
    }
    sim_app::frames(app, 3);
}

/// Every door has a body of its own in the world that stands now.
fn assert_doors_stand(app: &App) {
    let bodies = &sim_app::body(app).world;
    for id in doors() {
        let handle = app.objects.physics.handle(id).expect("the door has a body");
        let body = bodies.get(handle).expect("and it is in this world");
        assert_eq!(body.id, id);
        assert!(body.cell.is_some(), "it stands in a cell");
    }
}

/// Behaviour: login.second-login.the-world-is-reset-on-entry-and-nothing-carries-over
/// The player logs off beside a row of doors, and the next world is built: every body it was built
/// with is still there once its frames run. None is taken out for a door of the last one.
#[test]
fn the_objects_of_the_last_world_take_no_body_out_of_the_next() {
    let mut app = sim_app::app_with_recorded_body();
    send_doors(&mut app);
    assert_doors_stand(&app);

    app.probe_mut()
        .objects_mut()
        .apply_event(&SessionEvent::LoggedOff, LocalTime(3.0));
    app.process_logon_event_queue(vec![SessionEvent::LoggedOff]);
    assert!(app.world_state().is_none(), "the world is let go");

    app.load_static_scene(SceneConfig {
        landblock: DEFAULT_LANDBLOCK,
        character: true,
        land_radius: 1,
        scenery_radius: 1,
        cell_statics: true,
        mesh_collision: true,
        particles: false,
        ..Default::default()
    })
    .expect("the next world");
    let built: Vec<_> = (sim_app::body(&app).world.objects())
        .map(|(handle, body)| (handle, body.id))
        .collect();
    assert!(built.len() > DOORS as usize, "{} bodies", built.len());
    sim_app::frames(&mut app, 3);
    let bodies = &sim_app::body(&app).world;
    let gone = (built.iter())
        .filter(|(handle, id)| bodies.get(*handle).is_none_or(|b| b.id != *id))
        .count();
    assert_eq!(gone, 0, "bodies of the new world taken out");
    app.shutdown();
}

/// Behaviour: login.second-login.the-world-is-reset-on-entry-and-nothing-carries-over
/// The world is let go and built again around the player with its objects kept, as it is when a
/// data patch arrives in the world: each of them has a body in the new one.
#[test]
fn objects_kept_while_the_world_is_built_again_get_bodies_in_it() {
    let mut app = sim_app::app_with_recorded_body();
    send_doors(&mut app);
    app.process_logon_event_queue(vec![SessionEvent::WorldReset]);
    assert!(app.world_state().is_none(), "the world is let go");
    sim_app::frames(&mut app, 3);
    assert_doors_stand(&app);
    app.shutdown();
}
