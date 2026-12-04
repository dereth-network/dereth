//! The mip chains a server object's block-compressed pictures need are made together, across
//! threads, before the dispatch that builds the objects, and kept for the session: an object built
//! again later takes them as they are. Each object leaves its build with the same chains, the same
//! meshes and the same pictures on the device as when every upload makes its own chain, and the
//! dispatch does the same things in the same order. Driven through a real headless `App`: the
//! server's `Item_CreateObject` (`0xF745`) and `Item_DeleteObject` (`0xF747`). Station: Holtburg
//! (landblock `0xA9B4`), with objects whose pictures are block-compressed.
//! Fixture: the retail dats; fails without them or a headless device.
//!
//! Behaviour: none (how this client spreads and keeps work it already did, not a retail claim)

#![cfg(gpu)]

use dereth_client::app::App;
use dereth_client_net::client_session::SessionEvent;
use dereth_client_runtime::config::Config;
use dereth_client_runtime::scene::SceneConfig;
use dereth_primitives::{LocalTime, ObjectId, Vec3};
use dereth_protocol::objects::{ItemCreateObject, ItemDeleteObject, ObjectCreatePayload};
use dereth_protocol::types::{physicsdesc, PositionWire};
use dereth_protocol::Opcode;

const PLAYER: ObjectId = ObjectId(0x5000_0F30);
/// A land cell of Holtburg, where the player and the objects stand.
const HOME: u32 = 0xA9B4_0021;
/// Setups whose parts draw block-compressed pictures, each needing a chain the first time it is
/// uploaded.
const SETUPS: [u32; 6] = [
    0x0200_03B1,
    0x0200_03E6,
    0x0200_0344,
    0x0200_0384,
    0x0200_02EE,
    0x0200_01B3,
];
/// A creature, and an item it holds: the item's create names the creature as its holder.
const HOLDER: u32 = 0x0200_0001;
const HELD: u32 = 0x0200_036F;

fn app() -> App {
    App::new(Config {
        headless: true,
        sound: false,
        ui: false,
        width: 320,
        height: 240,
        dat_dir: dereth_dat::testing::dat_dir(),
        preferences_file: std::env::temp_dir()
            .join("dere-object-chains-not-created")
            .join("preferences.ini"),
        ..Config::default()
    })
    .unwrap_or_else(|e| panic!("the gpu tier needs a headless device and none opened: {e}"))
}

/// `Item_CreateObject 0xF745` for `id` of `setup`: standing at `at` in [`HOME`], or held by
/// `holder`.
fn create(id: ObjectId, setup: u32, at: Vec3, holder: Option<ObjectId>) -> SessionEvent {
    let mut p = ObjectCreatePayload {
        id,
        ..ObjectCreatePayload::default()
    };
    p.physicsdesc.bitfield |= physicsdesc::flags::SETUP;
    p.physicsdesc.setup_id = Some(setup);
    match holder {
        Some(h) => {
            p.physicsdesc.bitfield |= physicsdesc::flags::PARENT;
            p.physicsdesc.parent = Some((h, 1));
        }
        None => {
            p.physicsdesc.bitfield |= physicsdesc::flags::POSITION;
            p.physicsdesc.position = Some(PositionWire {
                objcell_id: HOME,
                frame: dereth_protocol::types::Frame {
                    origin: dereth_protocol::types::Vec3 {
                        x: at.x,
                        y: at.y,
                        z: at.z,
                    },
                    orientation: dereth_protocol::types::Quat::default(),
                },
            });
        }
    }
    p.physicsdesc.timestamps.instance = 1;
    let body = dereth_protocol::write_blob(&ItemCreateObject(p)).expect("the create encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::ITEM_CREATE_OBJECT,
        body: body[4..].to_vec(),
    }
}

/// `Item_DeleteObject 0xF747` for `id`.
fn delete(id: ObjectId) -> SessionEvent {
    let body = dereth_protocol::write_blob(&ItemDeleteObject {
        id,
        instance_sequence: 1,
    })
    .expect("the delete encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::ITEM_DELETE_OBJECT,
        body: body[4..].to_vec(),
    }
}

/// An `App` logged in at Holtburg, its pictures' chains taken from those kept or not (`keep`).
fn logged_in(keep: bool) -> App {
    logged_in_at(
        keep,
        SceneConfig::default().render.environment_texture_detail,
    )
}

/// [`logged_in`] with `Render.EnvironmentTextureDetail` at `detail`.
fn logged_in_at(keep: bool, detail: u32) -> App {
    let store = crate::common::dats();
    let mut app = app();
    let mut cfg = SceneConfig {
        landblock: 0xA9B4,
        character: true,
        ..SceneConfig::default()
    };
    cfg.render.environment_texture_detail = detail;
    app.probe_mut()
        .load_world(&store, cfg)
        .expect("Holtburg loads");
    app.world_scene_mut()
        .expect("a world")
        .draw
        .keep_object_chains(keep);
    app.probe_mut()
        .objects_mut()
        .apply_event(&SessionEvent::PlayerCreated(PLAYER), LocalTime(0.0));
    apply(
        &mut app,
        &[create(
            PLAYER,
            0x0200_0001,
            Vec3::new(96.0, 96.0, 0.0),
            None,
        )],
    );
    frames(&mut app, 4);
    app
}

fn apply(app: &mut App, events: &[SessionEvent]) {
    let now = LocalTime(app.clock().cur_time);
    for e in events {
        app.probe_mut().objects_mut().apply_event(e, now);
    }
}

fn frames(app: &mut App, n: u32) {
    for _ in 0..n {
        assert!(app.frame(), "the app's own frame loop ended early");
    }
}

/// The objects of [`SETUPS`], one of each, in a row near the player.
fn objects() -> Vec<(ObjectId, u32)> {
    SETUPS
        .iter()
        .enumerate()
        .map(|(i, &s)| (ObjectId(0x7000_0001 + u32::try_from(i).expect("six")), s))
        .collect()
}

fn create_all(app: &mut App) {
    let events: Vec<_> = objects()
        .into_iter()
        .zip(0u8..)
        .map(|((id, setup), i)| {
            create(
                id,
                setup,
                Vec3::new(80.0 + 4.0 * f32::from(i), 90.0, 0.0),
                None,
            )
        })
        .collect();
    apply(app, &events);
    frames(app, 1);
}

fn delete_all(app: &mut App) {
    let events: Vec<_> = objects().into_iter().map(|(id, _)| delete(id)).collect();
    apply(app, &events);
    frames(app, 2);
}

/// Chains this far: made by the device's uploads, made ahead, made on the frame one at a time,
/// and taken from those kept.
fn chains(app: &App) -> (u64, u64, u64, u64) {
    let kept = app.world_scene().expect("a world").draw.kept_chain_stats();
    (
        app.renderer().system_chains_built(),
        kept.built_ahead,
        kept.built_on_frame,
        kept.reused,
    )
}

fn since(after: (u64, u64, u64, u64), before: (u64, u64, u64, u64)) -> (u64, u64, u64, u64) {
    (
        after.0 - before.0,
        after.1 - before.1,
        after.2 - before.2,
        after.3 - before.3,
    )
}

/// **A dispatch's new objects make their pictures' chains together before the first is built, and
/// built again they make none; each upload making its own makes the same number both times.**
/// Six objects created in one dispatch, deleted, and created again. Kept: the first dispatch makes
/// its chains ahead and none in an upload or one at a time on the frame; the second makes none at
/// all and takes them from those kept. Not kept, the uploads make the same number of chains the
/// first time and again the second.
#[test]
fn a_dispatchs_objects_make_their_chains_together_and_once_a_session() {
    let mut kept = logged_in(true);
    let before = chains(&kept);
    create_all(&mut kept);
    let first = since(chains(&kept), before);
    delete_all(&mut kept);
    let before = chains(&kept);
    create_all(&mut kept);
    let again = since(chains(&kept), before);

    let mut inline = logged_in(false);
    let before = chains(&inline);
    create_all(&mut inline);
    let inline_first = since(chains(&inline), before);
    delete_all(&mut inline);
    let before = chains(&inline);
    create_all(&mut inline);
    let inline_again = since(chains(&inline), before);

    let made = first.1;
    assert!(made >= 10, "the objects' pictures need chains: {first:?}");
    assert_eq!(
        (first.0, first.2),
        (0, 0),
        "kept, the first dispatch makes every chain ahead: {first:?}"
    );
    assert_eq!(
        (again.0, again.1, again.2),
        (0, 0, 0),
        "kept, the objects built again make no chain: {again:?}"
    );
    assert!(
        again.3 >= made,
        "and take theirs from those kept: {again:?}"
    );
    assert_eq!(
        (inline_first.0, inline_again.0),
        (made, made),
        "each upload making its own makes as many, both times"
    );
}

/// **Each object leaves its build with the same meshes and the same pictures, every byte of every
/// level on the device, whether its chains were made ahead and kept or made by its uploads; and
/// the same again when it is built a second time from the chains kept.**
#[test]
fn objects_built_from_chains_made_ahead_and_kept_are_the_objects_their_uploads_build() {
    let mut digests = Vec::new();
    for keep in [true, false] {
        let mut app = logged_in(keep);
        create_all(&mut app);
        let first = app
            .renderer_mut()
            .server_object_digest()
            .expect("the pictures read back")
            .expect("a world");
        delete_all(&mut app);
        create_all(&mut app);
        let again = app
            .renderer_mut()
            .server_object_digest()
            .expect("the pictures read back")
            .expect("a world");
        digests.push((first, again));
    }
    assert_eq!(
        digests[0], digests[1],
        "the objects' meshes and pictures, kept and not"
    );
    assert_eq!(digests[0].0, digests[0].1, "built again, the same");
}

/// What a dispatch did to the world: each object, its holder, whether it is drawn and where; and
/// which objects the scene draws with which appearance.
fn dispatched(app: &App) -> String {
    let world = app.world_scene().expect("a world");
    let mut out = String::new();
    for (id, o) in &world.objects {
        out.push_str(&format!(
            "{id:?} parent {:?} drawn {} frame {:?} position {:?}\n",
            o.sim.parent, o.drawn, o.frame, o.sim.position
        ));
    }
    out.push_str(&format!("{:?}", world.draw.drawn_object_appearances()));
    out
}

/// **A dispatch does the same things whether its objects' chains are made ahead or not: a creature
/// and the item it holds, created together, join the world the same way, each drawn with the
/// same appearance.**
#[test]
fn making_chains_ahead_changes_nothing_a_dispatch_does() {
    let creature = ObjectId(0x7100_0001);
    let item = ObjectId(0x7100_0002);
    let mut seen = Vec::new();
    for keep in [true, false] {
        let mut app = logged_in(keep);
        apply(
            &mut app,
            &[
                create(creature, HOLDER, Vec3::new(90.0, 92.0, 0.0), None),
                create(item, HELD, Vec3::new(0.0, 0.0, 0.0), Some(creature)),
            ],
        );
        frames(&mut app, 2);
        let made = app
            .world_scene()
            .expect("a world")
            .draw
            .kept_chain_stats()
            .built_ahead;
        seen.push((dispatched(&app), made));
    }
    assert!(seen[0].1 > 0, "the held item's chains were made ahead");
    assert_eq!(seen[1].1, 0, "and not made ahead when not kept");
    assert_eq!(
        seen[0].0, seen[1].0,
        "the dispatch's effects, made ahead and not"
    );
}

/// `Render.EnvironmentTextureDetail` at its default, full-size pictures, and at `Low`, a quarter
/// of the size each way.
const FULL_DETAIL: u32 = 1;
const LOW_DETAIL: u32 = 3;
const FULL: u32 = dereth_render::texture::ImageScale::FullRes as u32;

/// The server objects of a Holtburg scene: [`SETUPS`] (a portal among them), a creature and the
/// item it holds.
fn populate(app: &mut App) {
    create_all(app);
    apply(
        app,
        &[
            create(
                ObjectId(0x7100_0001),
                HOLDER,
                Vec3::new(90.0, 92.0, 0.0),
                None,
            ),
            create(
                ObjectId(0x7100_0002),
                HELD,
                Vec3::new(0.0, 0.0, 0.0),
                Some(ObjectId(0x7100_0001)),
            ),
        ],
    );
    frames(app, 2);
}

/// What the scene draws of its objects, the body and the sky: each object and its appearance,
/// and the device's pictures of the objects, of the body and of the sky, every byte of every
/// level.
fn drawn_pictures(app: &mut App) -> (String, u64, (u64, u64, Option<u64>)) {
    let objects = dispatched(app);
    let renderer = app.renderer_mut();
    let pictures = renderer
        .server_object_digest()
        .expect("the pictures read back")
        .expect("a world");
    let world = renderer
        .world_pictures_digest()
        .expect("the pictures read back")
        .expect("a world");
    (objects, pictures, world)
}

/// Set `Render.EnvironmentTextureDetail` to `detail`, and let the frames apply it.
fn set_detail(app: &mut App, detail: u32) {
    app.world_scene_mut()
        .expect("a world")
        .draw
        .cfg
        .render
        .environment_texture_detail = detail;
    frames(app, 3);
}

/// **A texture detail change makes the server objects, the body and the sky again at the new
/// scale: at `Low` they draw what a session started at `Low` draws, back at full detail what they
/// drew before, and the same objects stand in the same places throughout.** Holtburg with the
/// body, six objects (a portal among them), a creature and the item it holds, and the sky: at
/// `Low`, every object's appearance and the pictures of the objects, the body and the sky, every
/// byte of every level, are those of a fresh session at `Low` on a device of its own, and no
/// full-size chain is kept.
#[test]
fn a_texture_detail_change_makes_the_objects_the_body_and_the_sky_again_at_the_new_scale() {
    let mut app = logged_in_at(true, FULL_DETAIL);
    populate(&mut app);
    let before = drawn_pictures(&mut app);
    let (builds, made) = {
        let draw = &app.world_scene().expect("a world").draw;
        (draw.stats.appearance_builds, draw.kept_chain_stats())
    };

    set_detail(&mut app, LOW_DETAIL);
    let at_low = drawn_pictures(&mut app);
    let draw = &app.world_scene().expect("a world").draw;
    let kept = draw.kept_chains_by_scale();
    let after = draw.kept_chain_stats();
    eprintln!(
        "a detail change at Holtburg: {} objects drawn; {} appearances built again; {} chains \
         made together, {} one at a time, {} taken as kept",
        draw.drawn_object_appearances().len(),
        draw.stats.appearance_builds - builds,
        after.built_ahead - made.built_ahead,
        after.built_on_frame - made.built_on_frame,
        after.reused - made.reused,
    );
    assert_eq!(kept.get(&FULL), None, "no full-size chain kept: {kept:?}");
    assert_eq!(
        at_low.0, before.0,
        "the same objects, with the same appearances"
    );

    let mut fresh = logged_in_at(true, LOW_DETAIL);
    populate(&mut fresh);
    let fresh_low = drawn_pictures(&mut fresh);
    drop(fresh);
    assert_eq!(
        (at_low.1, at_low.2),
        (fresh_low.1, fresh_low.2),
        "at Low after the change, the objects', the blocks', the body's and the sky's pictures \
         against a session started at Low"
    );

    set_detail(&mut app, FULL_DETAIL);
    assert_eq!(
        drawn_pictures(&mut app),
        before,
        "back at full detail, everything as before the change"
    );
    assert_eq!(
        app.world_scene()
            .expect("a world")
            .draw
            .stats
            .bake_unowned_releases,
        0,
        "every picture given back as often as it was taken"
    );
}
