//! A server object is drawn only while it stands in a cell, as the game draws objects through the
//! object lists of the cells they are in: one left out of every cell when its block moves out of
//! the nearest blocks is not drawn, and is drawn again on the frame it stands in a cell once more;
//! one sent into a block that is not whole yet is not drawn until it is put down there.
//! Fixture: the retail dats' Holtburg (0xA9B4) and the blocks south of it, a body built with no
//! device, portals sent by `0xF745`.

use super::*;
use dereth_primitives::{Frame, LandblockId, LocalTime, Position, Quat};

fn retail_store() -> std::sync::Arc<RetailDatStore> {
    std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }))
}

/// A place on the ground of `block`, a little above it.
fn on_ground(ws: &WorldState, block: u16, x: f32, y: f32) -> Position {
    let land = ws.character.as_ref().expect("a body").land();
    let z = land
        .ground_height(LandblockId(block), x, y)
        .expect("the ground");
    let mut cell = LandblockId(block).cell(1);
    let mut origin = Vec3::new(x, y, z + 0.5);
    dereth_physics::landdefs::adjust_to_outside(&mut cell, &mut origin);
    Position::new(cell, Frame::new(origin, Quat::IDENTITY))
}

/// What a run of frames saw of one object: frames it stood in a cell, frames it stood in none.
#[derive(Debug, Default)]
struct Seen {
    in_a_cell: u32,
    in_none: u32,
}

/// The world, its blocks, the object stream and its clock, stepped as the application steps them.
struct Run {
    store: std::sync::Arc<RetailDatStore>,
    cfg: SceneConfig,
    ws: WorldState,
    residency: BlockResidency,
    stream: crate::objects::ObjectStream,
    counters: crate::world_objects::ObjectCounters,
    now: f64,
}

impl Run {
    fn new() -> Self {
        let store = retail_store();
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            character: true,
            land_radius: 3,
            scenery_radius: 1,
            ..SceneConfig::default()
        };
        let (ws, residency) = load(&store, &cfg).expect("the world loads");
        Self {
            store,
            cfg,
            ws,
            residency,
            stream: crate::objects::ObjectStream::new(),
            counters: crate::world_objects::ObjectCounters::default(),
            now: 2.0,
        }
    }

    fn body_cell(&self, id: ObjectId) -> Option<CellId> {
        let c = self.ws.character.as_ref().expect("a body");
        c.world.get(c.world.by_object_id(id)?)?.cell
    }

    /// `n` frames, and on every one of them the object is drawn exactly when it stands in a cell.
    fn frames(&mut self, n: u32, id: ObjectId, seen: &mut Seen) {
        for _ in 0..n {
            self.now += 1.0 / 20.0;
            self.ws.last_object_time = self.now;
            crate::world_objects::sync_objects(
                &mut self.ws,
                &self.store,
                &self.cfg,
                &mut self.stream,
                &mut self.counters,
                &mut crate::world_objects::NoAppearance,
            )
            .expect("the objects synchronise");
            let c = self.ws.character.as_mut().expect("a body");
            self.stream
                .sync_physics_at(&self.store, &mut c.world, LocalTime(self.now));
            c.update(LocalTime(self.now));
            self.stream.publish_physics_cells(&mut c.world);
            let cell = self.body_cell(id);
            let drawn = self.ws.server_object_draw_cell(id);
            assert_eq!(
                drawn.is_some(),
                cell.is_some(),
                "{id:?} is drawn in {drawn:?} while it stands in {cell:?}"
            );
            if cell.is_some() {
                seen.in_a_cell += 1;
            } else {
                seen.in_none += 1;
            }
        }
    }

    /// The body is put at `to`, the window follows it, and what it lets go of leaves at once.
    fn walk(&mut self, to: Position) {
        self.ws
            .character
            .as_mut()
            .expect("a body")
            .set_position_simple(to);
        if let (_, Some(actions)) = crate::world_step::recenter(&mut self.ws, &self.cfg) {
            let _ = self.residency.queue(&mut self.ws, &self.cfg, &actions);
        }
        self.residency.stream(&mut self.ws, &self.store, &self.cfg);
        crate::world_objects::release_objects_let_go(&mut self.ws, &mut self.stream);
    }
}

/// Behaviour: objects.draw.only-an-object-standing-in-a-cell-is-drawn
///
/// **A portal left out of every cell is not drawn, and is drawn again on the frame it stands in
/// a cell once more.** A portal on Holtburg's ground stands and is drawn; the player walks two
/// blocks south and Holtburg's block lets it go: it stands in no cell and is not drawn, though the
/// client still holds it. The player walks back one block, Holtburg is one of the nearest blocks
/// again, and the portal is drawn from the frame it stands there.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_lost_object_is_not_drawn_and_is_drawn_again_on_the_frame_it_stands_in_a_cell() {
    const PORTAL: ObjectId = ObjectId(0x7000_0301);
    let mut run = Run::new();
    let at = on_ground(&run.ws, 0xA9B4, 60.0, 60.0);
    run.stream.apply_event(
        &super::tests::portal_created_at(PORTAL, at),
        LocalTime(run.now),
    );
    let mut before = Seen::default();
    run.frames(10, PORTAL, &mut before);
    assert!(before.in_a_cell > 0, "the portal never stood: {before:?}");

    let south = on_ground(&run.ws, 0xA9B2, 96.0, 96.0);
    run.walk(south);
    let mut away = Seen::default();
    run.frames(10, PORTAL, &mut away);
    assert_eq!(away.in_a_cell, 0, "the portal still stands two blocks out");
    assert!(
        run.stream.presence(PORTAL).is_some(),
        "the portal was forgotten"
    );
    assert_eq!(
        run.ws.server_object_draw_cell(PORTAL),
        None,
        "the portal is drawn while it stands in no cell"
    );

    let back = on_ground(&run.ws, 0xA9B3, 96.0, 96.0);
    run.walk(back);
    let mut again = Seen::default();
    run.frames(10, PORTAL, &mut again);
    assert!(
        again.in_a_cell > 0,
        "the portal never stood again: {again:?}"
    );
    assert!(
        run.ws.server_object_draw_cell(PORTAL).is_some(),
        "the portal is not drawn now it stands again"
    );
}

/// Behaviour: objects.draw.only-an-object-standing-in-a-cell-is-drawn
///
/// **A portal sent into a block that is not whole is not drawn until it is put down there, and is
/// drawn from that frame.** At Holtburg, a portal sent onto the ground of 0xA9B2, two blocks south,
/// waits out of the world and is not drawn; the player walks one block south, 0xA9B2 is built
/// with its objects, and the portal is drawn from the frame it stands there.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn an_object_waiting_for_its_block_is_not_drawn_until_it_stands_there() {
    const PORTAL: ObjectId = ObjectId(0x7000_0302);
    let mut run = Run::new();
    let at = on_ground(&run.ws, 0xA9B2, 60.0, 60.0);
    run.stream.apply_event(
        &super::tests::portal_created_at(PORTAL, at),
        LocalTime(run.now),
    );
    let mut waiting = Seen::default();
    run.frames(10, PORTAL, &mut waiting);
    assert!(run.stream.presence(PORTAL).is_some(), "the portal is held");
    assert_eq!(
        waiting.in_a_cell, 0,
        "the portal stood in a block not whole"
    );
    assert_eq!(
        run.ws.server_object_draw_cell(PORTAL),
        None,
        "the waiting portal is drawn"
    );

    let south = on_ground(&run.ws, 0xA9B3, 96.0, 190.0);
    run.walk(south);
    let mut placed = Seen::default();
    run.frames(10, PORTAL, &mut placed);
    assert!(placed.in_a_cell > 0, "the portal never stood: {placed:?}");
}
