//! The server's objects entering, changing and leaving the world, with no device: the
//! simulation half of object dispatch.
//!
//! A created object gets its `MotionDriver` (setup, motion table, script table, placement, scale,
//! description) and its `WorldObject`; a removed one loses it; positions, state words, placements,
//! movement buffers, vector updates and scripts reach the objects that exist. A presentation that
//! draws is told, through [`ObjectAppearance`], exactly where its drawing half has to follow: an
//! object removed, the removals done, an object's parts built, the body's parts changed. It
//! answers at the point it answers today, so its uploads keep their order and an upload that
//! fails stops the dispatch where it did.
//!
//! [`ObjectAppearance`]: crate::world_objects::ObjectAppearance

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use dereth_animation::MotionDriver;
use dereth_dat::RetailDatStore;
use dereth_physics::obj::{PhysicsState, StateSideEffects};
use dereth_primitives::{DataId, Frame, ObjectId, Vec3};

use crate::movement::to_anim_objdesc;
use crate::object_step::{ObjectSim, ObjectStepStats};
use crate::objects::ObjectStream;
use crate::scene::SceneConfig;
use crate::world_state::{WorldObject, WorldState};
use dereth_world_data::anim_assets::DatAnimAssets;

/// What object dispatch counted. A presentation that keeps its own counters folds these in after
/// each call.
#[derive(Debug, Default, Clone, Copy)]
pub struct ObjectCounters {
    /// The object step's counters, from the movement buffers applied.
    pub steps: ObjectStepStats,
    pub objdesc_setup_mismatch: u64,
    pub objdesc_failures: u64,
    pub objdescs_applied: u64,
    pub object_nodraw_set: u64,
    pub object_nodraw_cleared: u64,
    pub object_hidden_changed: u64,
    pub scripts_played: u64,
    pub scripts_unplayed: u64,
    pub vector_updates_applied: u64,
    pub vector_updates_deferred: u64,
    pub vector_updates_without_body: u64,
    pub character_states_applied: u64,
    pub restriction_effects_disabled: u64,
    pub restriction_effects_unplayed: u64,
    pub restriction_effects_played: u64,
    /// How many server objects the world holds, and how many of them animate, after a sync.
    pub server_objects: Option<usize>,
    pub server_objects_animated: Option<usize>,
}

impl ObjectCounters {
    fn fold_steps(&mut self, d: ObjectStepStats) {
        self.steps.remote_move_tos_failed += d.remote_move_tos_failed;
        if d.remote_move_tos_failed != 0 {
            self.steps.remote_last_move_to_error = d.remote_last_move_to_error;
        }
        self.steps.remote_target_updates += d.remote_target_updates;
        self.steps.remote_sticks_pulled += d.remote_sticks_pulled;
        self.steps.remote_sticks_applied += d.remote_sticks_applied;
        self.steps.remote_sticks_unresolved += d.remote_sticks_unresolved;
        self.steps.remote_move_tos_performed += d.remote_move_tos_performed;
    }

    fn script(&mut self, played: bool) {
        if played {
            self.scripts_played += 1;
        } else {
            self.scripts_unplayed += 1;
        }
    }

    fn nodraw(&mut self, on: bool) {
        if on {
            self.object_nodraw_set += 1;
        } else {
            self.object_nodraw_cleared += 1;
        }
    }
}

/// Where a presentation's drawing half follows object dispatch. Every method is called at the
/// point the drawing has to change, with the world as it stands there.
pub trait ObjectAppearance {
    /// What stops a dispatch: a drawing resource that could not be created.
    type Error;
    /// `id` has just left the world.
    fn removed(&mut self, ws: &WorldState, id: ObjectId);
    /// Every removal of this dispatch is done.
    fn removals_done(&mut self, ws: &WorldState);
    /// The body's parts changed: its setup was rebuilt, or the server's description was applied
    /// to it.
    ///
    /// # Errors
    /// The body's drawing could not be rebuilt.
    fn body_parts_changed(&mut self, ws: &WorldState) -> Result<(), Self::Error>;
    /// Server object `id` has just been built from `setup` and its wire description, and is about
    /// to join the world, or has just been dressed again where it stands; `driver` holds its parts.
    /// `is_player` when it is the local player's own object (only reached with no local body).
    ///
    /// # Errors
    /// The object's drawing could not be built; the dispatch stops there.
    fn object_built(
        &mut self,
        ws: &WorldState,
        id: ObjectId,
        setup: DataId,
        objdesc: &dereth_protocol::types::ObjDesc,
        driver: &MotionDriver,
        is_player: bool,
    ) -> Result<(), Self::Error>;
    /// The server objects this dispatch is about to build, each its setup and description, in
    /// the order it builds them, before the first: [`Self::object_built`] follows for each at the
    /// point it always has. Nothing about the dispatch depends on what this does.
    fn objects_to_build(
        &mut self,
        _ws: &WorldState,
        _assets: &Arc<DatAnimAssets>,
        _creates: &[(DataId, &dereth_protocol::types::ObjDesc)],
    ) {
    }
    /// Every create of this dispatch is done.
    fn creates_done(&mut self, ws: &WorldState);
}

/// The appearance of a presentation that draws nothing.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoAppearance;

impl ObjectAppearance for NoAppearance {
    type Error = std::convert::Infallible;
    fn removed(&mut self, _: &WorldState, _: ObjectId) {}
    fn removals_done(&mut self, _: &WorldState) {}
    fn body_parts_changed(&mut self, _: &WorldState) -> Result<(), Self::Error> {
        Ok(())
    }
    fn object_built(
        &mut self,
        _: &WorldState,
        _: ObjectId,
        _: DataId,
        _: &dereth_protocol::types::ObjDesc,
        _: &MotionDriver,
        _: bool,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn creates_done(&mut self, _: &WorldState) {}
}

/// Release the objects standing in the rooms, and on the land, of the blocks the window has just
/// moved out of the nearest blocks, and in the rooms held for the player that the player has
/// left ([`WorldState::released_rooms`], [`WorldState::released_land`]): they leave the world
/// and wait for their cells to come back. Called as soon as the window has let them go, so that
/// nothing stands in a block that is waiting for its static objects, and again before the object
/// dispatch for whatever is left.
pub fn release_objects_let_go(ws: &mut WorldState, stream: &mut ObjectStream) {
    if ws.released_rooms.is_empty() && ws.released_land.is_empty() {
        return;
    }
    let now = dereth_primitives::LocalTime(ws.last_object_time);
    let rooms = std::mem::take(&mut ws.released_rooms);
    let blocks = std::mem::take(&mut ws.released_land);
    if let Some(c) = ws.character.as_mut() {
        stream.release_room_obj_cells_with_physics(&rooms, now, &mut c.world);
        for b in blocks {
            stream.release_land_obj_cells_with_physics(b, now, &mut c.world);
        }
    }
}

/// Materialize pending removals and creates, and the local player's setup and appearance, before
/// any movement is dispatched: a create must install its movement manager before a later movement
/// event, and a target created earlier in the batch must exist when a move-to resolves it.
///
/// # Errors
/// Whatever the presentation's drawing half refuses.
pub fn prepare_object_dispatch<H: ObjectAppearance>(
    ws: &mut WorldState,
    store: &Arc<RetailDatStore>,
    cfg: &SceneConfig,
    stream: &mut ObjectStream,
    counters: &mut ObjectCounters,
    hooks: &mut H,
) -> Result<(), H::Error> {
    // The object stream's bodies take the same switch the cell statics do.
    stream.physics.mesh_collision = cfg.mesh_collision;
    // Object release for every cell the streaming window flushed, before the removal drain, for
    // the same reason cells are flushed before they are released: an object may not be left
    // pointing at a cell that has already gone. The clock is the object step's last, at most one
    // frame stale against a 25-second deferred-destruction timer.
    if !ws.released_interiors.is_empty() {
        let now = dereth_primitives::LocalTime(ws.last_object_time);
        for b in std::mem::take(&mut ws.released_interiors) {
            if let Some(c) = ws.character.as_mut() {
                stream.release_block_obj_cells_with_physics(b, now, &mut c.world);
            } else {
                stream.release_block_obj_cells(b, now);
            }
        }
    }
    release_objects_let_go(ws, stream);
    for id in stream.take_removed() {
        ws.objects.remove(&id);
        hooks.removed(ws, id);
    }
    hooks.removals_done(ws);
    let assets = anim_assets(ws, store);

    let local_body = ws.character.is_some();
    if !local_body {
        stream.discard_bodyless_player_dispatches();
    }
    // Latched for held-object placement, which runs without the stream.
    ws.player_object = stream.player();
    let created = stream.take_created();
    // An object made in this dispatch is made wearing its newest description.
    let mut redressed = stream.take_redressed();
    redressed.retain(|id| !created.contains(id));
    // The creates below that build a server object, and the ones dressed again, told to the
    // drawing half first: read from the stream, which nothing below changes before the create it
    // describes.
    let creates: Vec<(DataId, &dereth_protocol::types::ObjDesc)> = created
        .iter()
        .chain(redressed.iter().filter(|id| ws.objects.contains_key(id)))
        .filter(|&&id| !(local_body && stream.player() == Some(id)))
        .filter_map(|&id| stream.presence(id))
        .filter(|p| p.position.is_some() || p.parent.is_some())
        .filter_map(|p| Some((p.setup_id?, &p.objdesc)))
        .collect();
    if !creates.is_empty() {
        hooks.objects_to_build(ws, &assets, &creates);
    }
    drop(creates);
    for id in created {
        // The player's own object is already in the world as the body, which local physics
        // drives: the client has one physics body for the player, not two. His description still
        // has to reach that one part array.
        if local_body && stream.player() == Some(id) {
            describe_player(ws, stream, counters, hooks, id)?;
            // After the setup swap, which can build new parts. The camera lays its own fade over
            // this floor. Only a change of it, since giving the parts one shows any an animation
            // has hidden.
            if let (Some(p), Some(c)) = (stream.presence(id), ws.character.as_ref()) {
                let mut driver = c.driver_mut();
                if driver.translucency_original != p.translucency {
                    driver.change_described_translucency(p.translucency);
                }
            }
            continue;
        }
        let Some(p) = stream.presence(id) else {
            continue;
        };
        let Some(setup_id) = p.setup_id else { continue };
        // An object with neither a position nor a holder is in a container and not in the world.
        // `position` is where it is (republished off its live body); `server_position` is the
        // server's last word, which position edges are measured against.
        let (position, parent) = (p.position, p.parent);
        let wire_position = p.server_position;
        if position.is_none() && parent.is_none() {
            continue;
        }
        // Read here, applied after the insert below through the one path.
        let wire_state = stream.physics_state(id).unwrap_or(0);
        let (scale, mtable, translucency) = (p.scale, p.mtable_id, p.translucency);
        // The description's sound table overrides the setup's default, and a zero names none; a
        // description that names none keeps the setup's, where its script table below goes.
        let described_sound_table = p.sound_table.map(|t| (t != DataId(0)).then_some(t));
        let objdesc = to_anim_objdesc(&p.objdesc);
        let Some(setup) = dereth_animation::data::AnimAssets::setup(assets.as_ref(), setup_id)
        else {
            continue;
        };

        let mut driver =
            MotionDriver::new(Arc::clone(&assets) as Arc<dyn dereth_animation::data::AnimAssets>);
        if !driver.set_setup(Arc::clone(&setup)) {
            continue;
        }
        // Installing the motion table enters the default state, which queues the standing cycle.
        let animated = mtable.is_some_and(|mt| mt != DataId(0) && driver.set_motion_table(mt));
        // The description's script table replaces the setup's whether or not it names one: the
        // setup's is let go first and only a table the description names is taken up, so a
        // description naming none, or a zero, leaves the object with no table at all.
        driver.script_table = p.phs_table.filter(|t| *t != DataId(0));
        // The description's placement, after the motion table, with the named id, then key 0,
        // then the identity as the fallback chain.
        let placement = p.placement;
        driver
            .part_array
            .set_placement_frame(placement, &mut driver.sequence);
        // Object scale, folded into every part on top of the setup's own default scale.
        let scale = if scale > 0.0 { scale } else { 1.0 };
        driver.scale = scale;
        if (scale - 1.0).abs() > f32::EPSILON {
            driver
                .part_array
                .set_scale_internal(Vec3::new(scale, scale, scale));
        }
        // The create path applies the description to the object it just made: part swaps,
        // texture-map swaps and the shift palette, through the driver so a swap is resolved
        // against the dat.
        if !objdesc.part_changes.is_empty()
            || !objdesc.texture_changes.is_empty()
            || !objdesc.subpalettes.is_empty()
        {
            if !driver.do_obj_desc_changes_from_default(&objdesc) {
                counters.objdesc_failures += 1;
            }
            counters.objdescs_applied += 1;
        }
        // The description's translucency: the object is drawn that see-through, and nothing
        // that fades it later makes it more solid than that.
        driver.set_described_translucency(translucency);
        // With a local body the player never reaches here; without one the server's copy of him
        // is the only body there is.
        let is_player = stream.player() == Some(id);
        hooks.object_built(ws, id, setup_id, &p.objdesc, &driver, is_player)?;
        // A held object has no frame of its own until its holder is placed; the identity stands
        // in for one frame and is never drawn, because parts are updated before any submission.
        let frame = position.map_or_else(Frame::default, |q| {
            crate::world_step::render_frame_of(ws, cfg.landblock, q)
        });
        ws.objects.insert(
            id,
            WorldObject {
                id,
                sim: ObjectSim {
                    driver: Rc::new(RefCell::new(driver)),
                    physics_handle: None,
                    pending_physics_effects: Vec::new(),
                    target_updates_seen: 0,
                    position,
                    parent,
                    // The constructor's word; the description's is applied below through the
                    // same path a state-word message takes.
                    state: PhysicsState::DEFAULT,
                    update_time: 0.0,
                    animated,
                    // The create's own position is the first the received-position handler would
                    // have delivered, so the edge starts armed at it.
                    server_position: wire_position,
                    // Filled in once the body this object's part array produced exists.
                    radius: 0.0,
                    height: 0.0,
                },
                is_player,
                wire_state: PhysicsState::DEFAULT.0,
                // A held object has no place until its holder is found.
                drawn: parent.is_none(),
                // Put on it with the rest at the end of the dispatch, before anything is drawn.
                other_world: None,
                frame,
                placement,
                sound_table: described_sound_table.unwrap_or(setup.default_sound_table),
                between: crate::between_ticks::BetweenTicks::default(),
                weenie: stream
                    .world
                    .weenie(id)
                    .map(|w| w.pwd.wcid)
                    .filter(|w| *w != 0),
                held_launcher: false,
            },
        );
        // The create path sets the description's state word on the object it just built, then
        // (second arm) sets its parent, whose tail forces no-draw on under a hidden holder.
        apply_object_state(ws, cfg, counters, id, PhysicsState(wire_state));
        if parent.is_some() {
            reparent_nodraw(ws, cfg, counters, id, None, parent);
        }
        // Entering the world is owed until the description's movement buffer has been applied.
        if parent.is_none() && position.is_some() {
            ws.entering_world.push(id);
        }
    }
    for id in redressed {
        if local_body && stream.player() == Some(id) {
            describe_player(ws, stream, counters, hooks, id)?;
        } else {
            redress_object(ws, stream, counters, hooks, id)?;
        }
    }
    // A merged description can change scale without queuing a geometry rebuild.
    if let Some(scale) = stream
        .player()
        .and_then(|id| stream.presence(id))
        .map(|p| p.scale)
    {
        if let Some(character) = ws.character.as_mut() {
            let scale = if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            };
            if character.scale != scale {
                character.set_scale(scale);
            }
        }
    }
    hooks.creates_done(ws);
    Ok(())
}

/// The stream's setup, script table and description of the player's own object `id`, on the body.
fn describe_player<H: ObjectAppearance>(
    ws: &mut WorldState,
    stream: &ObjectStream,
    counters: &mut ObjectCounters,
    hooks: &mut H,
    id: ObjectId,
) -> Result<(), H::Error> {
    let Some(p) = stream.presence(id) else {
        return Ok(());
    };
    apply_player_objdesc(
        ws,
        counters,
        hooks,
        p.setup_id,
        p.mtable_id,
        p.scale,
        &p.objdesc,
    )?;
    // After the setup swap, because installing a setup installs its default script table
    // and would otherwise stamp over the server's. As for any object, the setup's is let go
    // whether or not the description names one.
    if let Some(c) = ws.character.as_ref() {
        c.driver_mut().script_table = p.phs_table.filter(|t| *t != DataId(0));
    }
    Ok(())
}

/// Put server object `id`'s newest description on the body it has, and draw it so. The body goes on
/// with what it was doing: a dead one lies where it fell and a walking one keeps walking. One with
/// no body yet is made wearing the description.
fn redress_object<H: ObjectAppearance>(
    ws: &mut WorldState,
    stream: &ObjectStream,
    counters: &mut ObjectCounters,
    hooks: &mut H,
    id: ObjectId,
) -> Result<(), H::Error> {
    let (Some(p), Some(o)) = (stream.presence(id), ws.objects.get(&id)) else {
        return Ok(());
    };
    let Some(setup) = p.setup_id else {
        return Ok(());
    };
    let is_player = o.is_player;
    let driver = Rc::clone(&o.sim.driver);
    let mut driver = driver.borrow_mut();
    if !driver.do_obj_desc_changes_from_default(&to_anim_objdesc(&p.objdesc)) {
        counters.objdesc_failures += 1;
    }
    counters.objdescs_applied += 1;
    hooks.object_built(ws, id, setup, &p.objdesc, &driver, is_player)
}

/// The server objects `messages` create that will stand in the world (each its setup and
/// description, in the order they come): every `Item_CreateObject` (`0xF745`) with a setup and a
/// place or a holder, but the player's own.
pub fn waiting_creates<'a>(
    messages: impl Iterator<Item = &'a dereth_primitives::IncomingMessage>,
    player: Option<ObjectId>,
) -> Vec<(DataId, dereth_protocol::types::ObjDesc)> {
    messages
        .filter(|m| m.opcode == dereth_protocol::Opcode::ITEM_CREATE_OBJECT.0)
        .filter_map(|m| {
            dereth_protocol::read_body_padded::<dereth_protocol::objects::ItemCreateObject>(&m.body)
                .ok()
        })
        .filter(|m| {
            let p = &m.0.physicsdesc;
            Some(m.0.id) != player && (p.position.is_some() || p.parent.is_some())
        })
        .filter_map(|m| Some((DataId(m.0.physicsdesc.setup_id?), m.0.objdesc)))
        .collect()
}

/// The world's animation assets, made the first time they are wanted.
pub fn anim_assets(ws: &mut WorldState, store: &Arc<RetailDatStore>) -> Arc<DatAnimAssets> {
    match &ws.anim_assets {
        Some(a) => Arc::clone(a),
        None => {
            let a = Arc::new(DatAnimAssets::new(Arc::clone(store)));
            ws.anim_assets = Some(Arc::clone(&a));
            a
        }
    }
}

/// The parts a server object created from `setup` and described by `objdesc` is drawn with, as
/// [`prepare_object_dispatch`] builds them: the setup's parts with the description's part swaps,
/// texture-map swaps and shift palette applied. `None` where the setup will not build. Nothing
/// is changed.
#[must_use]
pub fn parts_of_create(
    assets: &Arc<DatAnimAssets>,
    setup: DataId,
    objdesc: &dereth_protocol::types::ObjDesc,
) -> Option<Vec<dereth_animation::parts::PhysicsPart>> {
    let setup = dereth_animation::data::AnimAssets::setup(assets.as_ref(), setup)?;
    let mut driver =
        MotionDriver::new(Arc::clone(assets) as Arc<dyn dereth_animation::data::AnimAssets>);
    if !driver.set_setup(setup) {
        return None;
    }
    let objdesc = to_anim_objdesc(objdesc);
    if !objdesc.part_changes.is_empty()
        || !objdesc.texture_changes.is_empty()
        || !objdesc.subpalettes.is_empty()
    {
        driver.do_obj_desc_changes_from_default(&objdesc);
    }
    Some(driver.part_array.parts)
}

/// The server's setup and description for the local player, applied to the body: the setup
/// rebuilt first (the body has to be the server's body before an index into it means anything),
/// then the description through the driver.
fn apply_player_objdesc<H: ObjectAppearance>(
    ws: &mut WorldState,
    counters: &mut ObjectCounters,
    hooks: &mut H,
    setup_id: Option<DataId>,
    mtable_id: Option<DataId>,
    scale: f32,
    od: &dereth_protocol::types::ObjDesc,
) -> Result<(), H::Error> {
    if ws.character.is_none() {
        return Ok(());
    }
    let mut rebuilt = false;
    if let Some(want) = setup_id {
        // Unconditionally: the setter owns the "it is already that setup" decision.
        let Some(c) = ws.character.as_mut() else {
            return Ok(());
        };
        match c.set_setup_id(want, mtable_id) {
            Ok(changed) => rebuilt = changed,
            Err(e) => {
                // The body is untouched (both halves are resolved before anything changes), so
                // refusing the description leaves a consistent object.
                counters.objdesc_setup_mismatch += 1;
                tracing::warn!(
                    "the server's player setup record {:#010X} would not build \
                     ({e}); the description is refused",
                    want.0
                );
                return Ok(());
            }
        }
        if rebuilt {
            if let Some(c) = ws.character.as_ref() {
                ws.character_sound_table = crate::world_build::body_sound_table(c);
                // The new parts are as see-through as the body was, whatever else the
                // description changes.
                let mut driver = c.driver_mut();
                let t = driver.translucency;
                if t != 0.0 {
                    driver.set_translucency_internal(t);
                }
            }
        }
    }
    if let Some(character) = ws.character.as_mut() {
        character.set_scale(scale);
    }
    let anim = to_anim_objdesc(od);
    if anim == dereth_animation::parts::ObjDesc::default() {
        // A rebuild with nothing to apply still changed the parts.
        if rebuilt {
            hooks.body_parts_changed(ws)?;
        }
        return Ok(());
    }
    {
        let Some(c) = ws.character.as_ref() else {
            return Ok(());
        };
        // Through the driver, whose asset provider resolves the replacements.
        if !c.driver_mut().do_obj_desc_changes_from_default(&anim) {
            counters.objdesc_failures += 1;
        }
    }
    counters.objdescs_applied += 1;
    hooks.body_parts_changed(ws)
}

/// Give pending objects their simulation, then apply positions, state words, placements, movement,
/// world entry and vector updates to the objects that exist, and play the queued scripts.
///
/// # Errors
/// Whatever the presentation's drawing half refuses.
pub fn sync_objects<H: ObjectAppearance>(
    ws: &mut WorldState,
    store: &Arc<RetailDatStore>,
    cfg: &SceneConfig,
    stream: &mut ObjectStream,
    counters: &mut ObjectCounters,
    hooks: &mut H,
) -> Result<(), H::Error> {
    prepare_object_dispatch(ws, store, cfg, stream, counters, hooks)?;
    let local_body = ws.character.is_some();
    // Positions and movement buffers apply to objects that already exist, so after the creates.
    let ids: Vec<ObjectId> = ws.objects.keys().copied().collect();
    // With a local body the player's position belongs to the body; his movement buffer is not
    // thrown away, because a use on something out of reach is answered with a move-to addressed to
    // him, and executing it is the whole approach walk.
    if local_body {
        if let Some(id) = stream.player() {
            if let Some(buf) = stream.take_movement(id) {
                ws.dispatch_player_movement(&buf, stream);
            }
        }
    }
    let player = stream.player();
    for id in ids.iter().copied() {
        // The parent travels with the position: a position event clears the parent and a
        // parent event clears the position. `server_position` is the wire's edge; the achieved
        // position comes off the body.
        if let Some((pos, par)) = stream.presence(id).map(|p| (p.server_position, p.parent)) {
            let mut was: Option<Option<(ObjectId, u32)>> = None;
            if let Some(o) = ws.objects.get_mut(&id) {
                // The holder's hidden bit decides no-draw on attach and detach, so the change is
                // recorded here and acted on once the borrow is released.
                if o.sim.parent != par {
                    was = Some(o.sim.parent);
                }
                // An edge, not a level: re-applying the cached copy every frame would stamp the
                // server's last word over a stuck object's pull toward its target.
                if o.sim.server_position != pos {
                    o.sim.server_position = pos;
                    o.sim.position = pos;
                }
                o.sim.parent = par;
            }
            if let Some(before) = was {
                reparent_nodraw(ws, cfg, counters, id, before, par);
            }
        }
        // The state word reaching the parts, gated on it having changed: applying it also forces
        // no-draw on children, and re-running every frame would fight itself.
        if let Some(w) = stream.physics_state(id) {
            if ws.objects.get(&id).is_some_and(|o| o.wire_state != w) {
                apply_object_state(ws, cfg, counters, id, PhysicsState(w));
            }
        }
        // A new placement re-poses an object, except under a playing animation (the placement is
        // only what the sequence falls back to).
        if let Some(pid) = stream.take_pending_placement(id) {
            if let Some(o) = ws.objects.get_mut(&id) {
                if !o.sim.driver.borrow().sequence.has_anims() && o.placement != pid {
                    o.placement = pid;
                    let mut driver = o.sim.driver.borrow_mut();
                    let MotionDriver {
                        part_array,
                        sequence,
                        ..
                    } = &mut *driver;
                    part_array.set_placement_frame(pid, sequence);
                    stream.placement_installed(id, pid);
                }
            }
        }
        // Movement unpacking for a remote object resolves ids against the whole object table.
        if let Some(buf) = stream.take_movement(id) {
            if ws.objects.contains_key(&id) {
                apply_movement(ws, counters, id, &buf, stream, player == Some(id));
            }
        }
        // The create path's animation tail, now that the description's movement buffer has been
        // unpacked: movement unpacking, then entering the world.
        if let Some(at) = ws.entering_world.iter().position(|e| *e == id) {
            ws.entering_world.swap_remove(at);
            if let Some(o) = ws.objects.get(&id) {
                o.sim.driver.borrow_mut().enter_world();
            }
        }
        // Velocity, then angular velocity, unconditionally on each other.
        if let Some((velocity, omega)) = stream.take_vector_update(id) {
            let now = ws.last_object_time;
            let body = ws
                .character
                .as_mut()
                .and_then(|c| c.world.by_object_id(id).and_then(|h| c.world.get_mut(h)));
            if let Some(body) = body {
                body.set_velocity(velocity, now);
                body.set_omega(omega);
                counters.vector_updates_applied += 1;
            } else if stream.park_vector_update(id, (velocity, omega)) {
                // Re-parked: a create's own velocity reaches here the frame before its body is
                // made, and dropping it would drop every projectile's launch.
                counters.vector_updates_deferred += 1;
            } else {
                // The object left the table between the take and the put-back.
                counters.vector_updates_without_body += 1;
            }
        }
    }
    // Anything still owed a world entry names an object no longer in the table.
    ws.entering_world.clear();
    apply_other_worlds_look(ws, stream);
    // The radius and height a move-to, a turn-to and a stick read off each body.
    ws.refresh_object_geometry(stream);
    // A new voyeur's first update for any subscription this batch created, with the world as it
    // stands when the arm is applied.
    ws.resolve_object_targets(dereth_primitives::LocalTime(ws.last_object_time));

    counters.server_objects = Some(ws.objects.len());
    counters.server_objects_animated = Some(ws.objects.values().filter(|o| o.sim.animated).count());
    // The player's own state word reaches his body, which is the one physics body the per-object
    // loop above does not cover. Before the script drain, so a hide and its script land in wire
    // order.
    if let (Some(pid), true) = (ws.player_object, ws.character.is_some()) {
        if let Some(w) = stream.physics_state(pid) {
            if ws.character_state.0 != w {
                apply_character_state(ws, cfg, counters, pid, PhysicsState(w));
                counters.character_states_applied += 1;
            }
        }
    }
    // The house barrier's sparks: the barrier's script played on the mover, unless the player's
    // option disables it. A disabled or missing effect still leaves the barrier solid.
    let disabled = stream
        .world
        .player_system
        .options
        .disable_house_restriction_effects();
    for (mover, barrier, intensity) in std::mem::take(&mut ws.pending_restriction_effects) {
        if disabled {
            counters.restriction_effects_disabled += 1;
            continue;
        }
        let Some(script) = stream
            .world
            .weenie(barrier)
            .and_then(|w| w.pwd.pscript)
            .filter(|s| *s != 0)
        else {
            counters.restriction_effects_unplayed += 1;
            continue;
        };
        if ws.play_script_type(mover, u32::from(script), intensity) {
            counters.restriction_effects_played += 1;
        } else {
            counters.restriction_effects_unplayed += 1;
        }
    }
    // Portal-storm warnings play on the player's body, at intensity zero (brewing) or one
    // (imminent); with no body yet they play nothing.
    let storms = stream.world.take_portal_storm_scripts();
    let storm_player = stream.world.player;
    for intensity in storms {
        let played = storm_player.is_some_and(|p| {
            ws.play_own_script(
                p,
                dereth_client_model::portal_storm::PS_PORTAL_STORM,
                intensity,
            )
        });
        counters.script(played);
    }
    for e in stream.take_script_events() {
        let played = match e {
            crate::objects::ScriptEvent::Type {
                id,
                script_type,
                intensity,
            } => {
                // An int on the wire and an unsigned table key: a negative one names no row.
                #[allow(clippy::cast_sign_loss)]
                let script_type = script_type as u32;
                ws.play_script_type(id, script_type, intensity)
            }
            crate::objects::ScriptEvent::Id { id, script } => ws.play_script_id(id, script),
        };
        counters.script(played);
    }
    mark_launcher_holders(ws, stream);
    Ok(())
}

/// Draw each player of another world, and everything one holds, by the player's choice, read as
/// it stands now so a change shows at once: Hidden keeps it out of the picture
/// ([`WorldObject::hidden`]), Faded raises its translucency to the faded amount, and otherwise it
/// is as the world described it. The translucency becomes the object's floor, so neither an
/// animation's fade nor the camera's draws it more solid than that.
///
/// This is the one place the choice reaches an object. One that is no longer theirs, let go of or
/// described as something else, is given back here as the world described it, and an object that
/// never was is never touched. A world with none of them in it, which has none left to give back
/// either, is not walked at all.
pub fn apply_other_worlds_look(ws: &mut WorldState, stream: &ObjectStream) {
    if stream.world.players_of_other_worlds().is_empty() && !ws.other_worlds_drawn {
        return;
    }
    let chosen = dereth_client_contract::options::other_worlds::Look::chosen();
    ws.other_worlds_drawn = false;
    for (id, o) in &mut ws.objects {
        let look = stream.world.player_of_another_world(*id).map(|_| chosen);
        if look.is_none() && o.other_world.is_none() {
            continue;
        }
        o.other_world = look;
        ws.other_worlds_drawn |= look.is_some();
        if o.hidden() {
            // At once, not at the next placement: this frame is drawn, and the sounds the world
            // names on it are played, before that.
            o.drawn = false;
        }
        let described = stream.presence(*id).map_or(0.0, |p| p.translucency);
        let want = look.map_or(described, |l| l.translucency(described));
        let mut driver = o.sim.driver.borrow_mut();
        // An edge, not a level: at what the choice gives it, a fade it is playing is left to run.
        if driver.translucency_original != want {
            driver.change_described_translucency(want);
        }
    }
}

/// Every object holding a launcher marked as having held one ([`WorldObject::held_launcher`]),
/// whichever arrived first, the holder or what it holds.
fn mark_launcher_holders(ws: &mut WorldState, stream: &ObjectStream) {
    let holders: Vec<ObjectId> = ws
        .objects
        .iter()
        .filter_map(|(id, o)| {
            let (holder, _) = o.sim.parent?;
            stream
                .world
                .weenie(*id)
                .is_some_and(|w| is_launcher(&w.pwd))
                .then_some(holder)
        })
        .collect();
    for h in holders {
        if let Some(o) = ws.objects.get_mut(&h) {
            o.held_launcher = true;
        }
    }
}

/// Whether the item `pwd` describes is a launcher: a missile weapon, used as one, that shoots
/// ammunition (a bow, crossbow, sling or atlatl), not the ammunition itself or a weapon thrown
/// whole (a dart, a throwing dagger).
fn is_launcher(pwd: &dereth_protocol::types::PublicWeenieDesc) -> bool {
    const MISSILE_WEAPON: u32 = 0x100;
    const USED_AS_MISSILE: u8 = 2;
    pwd.obj_type & MISSILE_WEAPON != 0
        && pwd.combat_use == Some(USED_AS_MISSILE)
        && pwd.ammo_type.is_some_and(|a| a != 0)
}

/// Hand a server movement buffer to the animation runtime: the whole of movement unpacking for a
/// remote object.
fn apply_movement(
    ws: &mut WorldState,
    counters: &mut ObjectCounters,
    id: ObjectId,
    buf: &dereth_protocol::movement::MovementBuffer,
    stream: &ObjectStream,
    is_the_player: bool,
) {
    let mut d = ObjectStepStats::default();
    let now = ws.last_object_time;
    crate::movement::apply_movement(
        &mut ws.objects,
        &mut ws.character,
        &mut d,
        now,
        id,
        buf,
        stream,
        is_the_player,
    );
    counters.fold_steps(d);
}

/// Apply a state word to an object: its no-draw bit to its parts, and its hidden bit's script and
/// its children's no-draw, when the configuration draws object state. A change of the hidden bit
/// always drops the object's link animations.
pub fn apply_object_state(
    ws: &mut WorldState,
    cfg: &SceneConfig,
    counters: &mut ObjectCounters,
    id: ObjectId,
    s: PhysicsState,
) {
    let draw = cfg.object_state_draw;
    let eff = {
        let Some(o) = ws.objects.get_mut(&id) else {
            return;
        };
        let eff = StateSideEffects::between(o.sim.state, s);
        o.sim.state = s;
        o.wire_state = s.0;
        if draw {
            if let Some(on) = eff.nodraw {
                o.sim
                    .driver
                    .borrow_mut()
                    .part_array
                    .set_no_draw_internal(on);
            }
        }
        eff
    };
    if draw {
        if let Some(on) = eff.nodraw {
            counters.nodraw(on);
        }
        if let Some(on) = eff.hidden {
            counters.object_hidden_changed += 1;
            play_hidden_script(ws, counters, id, on);
            force_child_nodraw(ws, counters, id, on);
        }
    }
    if eff.hidden.is_some() {
        if let Some(o) = ws.objects.get(&id) {
            o.sim.driver.borrow_mut().remove_link_animations();
        }
    }
}

/// Hiding plays script type 118, unhiding 117, on the object, in a cell or not: a teleport's hide
/// lands while the body waits out of the world for its destination.
fn play_hidden_script(
    ws: &mut WorldState,
    counters: &mut ObjectCounters,
    id: ObjectId,
    hidden: bool,
) -> bool {
    let script_type = if hidden { 118 } else { 117 };
    let played = ws.play_hidden_script(id, script_type);
    counters.script(played);
    played
}

/// Apply a state word to the local body: to its physics state (a hidden body neither collides nor
/// reports collisions) and, when the configuration draws object state, to its parts, its hidden
/// script and its children.
pub fn apply_character_state(
    ws: &mut WorldState,
    cfg: &SceneConfig,
    counters: &mut ObjectCounters,
    id: ObjectId,
    s: PhysicsState,
) {
    let eff = StateSideEffects::between(ws.character_state, s);
    let mut physical = s;
    if let Some(hidden) = eff.hidden {
        physical.set_ignores_collisions(hidden);
        physical.set_reports_collisions(!hidden);
    }
    ws.character_state = s;
    if let Some(c) = ws.character.as_mut() {
        if let Some(body) = c.world.get_mut(c.handle) {
            let _ = body.set_state(physical);
        }
    }
    if cfg.object_state_draw {
        if let Some(on) = eff.nodraw {
            if let Some(c) = ws.character.as_ref() {
                c.driver_mut().part_array.set_no_draw_internal(on);
            }
            counters.nodraw(on);
        }
        if let Some(on) = eff.hidden {
            counters.object_hidden_changed += 1;
            play_hidden_script(ws, counters, id, on);
            force_child_nodraw(ws, counters, id, on);
        }
    }
    if eff.hidden.is_some() {
        if let Some(c) = ws.character.as_ref() {
            c.driver_mut().remove_link_animations();
        }
    }
}

fn force_child_nodraw(
    ws: &mut WorldState,
    counters: &mut ObjectCounters,
    holder: ObjectId,
    on: bool,
) {
    let children: Vec<ObjectId> = ws
        .objects
        .iter()
        .filter(|(_, c)| c.sim.parent.is_some_and(|(h, _)| h == holder))
        .map(|(id, _)| *id)
        .collect();
    for id in children {
        set_child_nodraw(ws, counters, id, on);
    }
}

fn set_child_nodraw(ws: &mut WorldState, counters: &mut ObjectCounters, id: ObjectId, on: bool) {
    {
        let Some(c) = ws.objects.get_mut(&id) else {
            return;
        };
        c.sim.state.set_nodraw_bit(on);
        c.sim
            .driver
            .borrow_mut()
            .part_array
            .set_no_draw_internal(on);
    }
    counters.nodraw(on);
}

/// An object changing holder takes the new holder's hidden bit: no-draw forced on joining a hidden
/// holder, and cleared on leaving one for a visible holder or none.
pub fn reparent_nodraw(
    ws: &mut WorldState,
    cfg: &SceneConfig,
    counters: &mut ObjectCounters,
    id: ObjectId,
    before: Option<(ObjectId, u32)>,
    after: Option<(ObjectId, u32)>,
) {
    if !cfg.object_state_draw {
        return;
    }
    let hidden = |s: &WorldState, h: Option<(ObjectId, u32)>| {
        h.is_some_and(|(h, _)| s.objects.get(&h).is_some_and(|o| o.sim.state.is_hidden()))
    };
    let (left, joined) = (hidden(ws, before), hidden(ws, after));
    if left != joined {
        set_child_nodraw(ws, counters, id, joined);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_client_net::client_session::SessionEvent;
    use dereth_primitives::{LocalTime, Position};
    use dereth_protocol::objects::{
        ItemCreateObject, ItemObjDescEvent, ItemUpdateObject, ObjectCreatePayload,
    };
    use dereth_protocol::types::physicsdesc::flags;
    use dereth_protocol::Opcode;

    const DRUDGE: u32 = 0x0200_07DD;
    const DRUDGE_MOTIONS: u32 = 0x0900_0008;
    const HUMAN: u32 = 0x0200_0001;
    const HUMAN_MOTIONS: u32 = 0x0900_0001;

    /// Holtburg with the local body standing in it, and nothing the server has sent.
    fn holtburg() -> (Arc<RetailDatStore>, SceneConfig, WorldState) {
        let store = Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
            panic!(
                "the retail dats are this test's oracle and they are not under {}",
                dereth_dat::testing::dat_dir().display()
            )
        }));
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            character: true,
            ..SceneConfig::default()
        };
        let (ws, _) = crate::world_build::load(&store, &cfg).expect("the world loads");
        (store, cfg, ws)
    }

    /// A creature's description, `east` metres east of `at`, naming `translucency` if any.
    fn described(
        id: ObjectId,
        (setup, motions): (u32, u32),
        at: Position,
        east: f32,
        translucency: Option<f32>,
    ) -> ObjectCreatePayload {
        let mut bitfield = flags::POSITION | flags::SETUP | flags::MTABLE;
        if translucency.is_some() {
            bitfield |= flags::TRANSLUCENCY;
        }
        let o = at.frame.origin;
        ObjectCreatePayload {
            id,
            physicsdesc: dereth_protocol::types::PhysicsDesc {
                bitfield,
                state: 0x0000_0408,
                setup_id: Some(setup),
                mtable_id: Some(motions),
                translucency,
                position: Some(dereth_protocol::types::PositionWire {
                    objcell_id: at.cell.0,
                    frame: dereth_protocol::types::Frame {
                        origin: Vec3::new(o.x + east, o.y, o.z).into(),
                        orientation: dereth_primitives::Quat::IDENTITY.into(),
                    },
                }),
                timestamps: dereth_protocol::types::PhysicsTimestamps {
                    instance: 1,
                    ..dereth_protocol::types::PhysicsTimestamps::default()
                },
                ..dereth_protocol::types::PhysicsDesc::default()
            },
            ..Default::default()
        }
    }

    fn send(stream: &mut ObjectStream, opcode: Opcode, body: Vec<u8>) {
        stream.apply_event(&SessionEvent::WorldObject { opcode, body }, LocalTime(1.0));
        stream.world.update_visible_object_list();
    }

    fn sync(
        ws: &mut WorldState,
        store: &Arc<RetailDatStore>,
        cfg: &SceneConfig,
        stream: &mut ObjectStream,
    ) {
        sync_objects(
            ws,
            store,
            cfg,
            stream,
            &mut ObjectCounters::default(),
            &mut NoAppearance,
        )
        .expect("the objects synchronise");
    }

    /// Each part's translucency: `Some(t)` for a part drawn through a translucent material,
    /// `None` for a solid one, and `1.0` for a hidden one.
    fn translucencies(d: &MotionDriver) -> Vec<Option<f32>> {
        d.part_array
            .parts
            .iter()
            .map(|p| {
                if p.no_draw() {
                    Some(1.0)
                } else {
                    p.material.map(|m| m.translucency)
                }
            })
            .collect()
    }

    fn object_translucencies(ws: &WorldState, id: ObjectId) -> Vec<Option<f32>> {
        let o = ws.objects.get(&id).expect("the object is made");
        translucencies(&o.sim.driver.borrow())
    }

    /// Behaviour: rendering.translucency.a-see-through-object-stays-so-until-it-is-described-afresh
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_see_through_object_stays_so_until_it_is_described_afresh() {
        let (store, cfg, mut ws) = holtburg();
        let at = ws.character.as_ref().expect("a body").position();
        let mut stream = ObjectStream::new();
        let (ghost, drudge) = (ObjectId(0x8300_0201), ObjectId(0x8300_0202));
        let ghostly = |t| described(ghost, (DRUDGE, DRUDGE_MOTIONS), at, 3.0, t);
        let create = |p| dereth_protocol::write_body(&ItemCreateObject(p)).expect("encode");
        let update = |p| dereth_protocol::write_body(&ItemUpdateObject(p)).expect("encode");
        send(
            &mut stream,
            Opcode::ITEM_CREATE_OBJECT,
            create(ghostly(Some(0.5))),
        );
        let solid = described(drudge, (DRUDGE, DRUDGE_MOTIONS), at, 6.0, None);
        send(&mut stream, Opcode::ITEM_CREATE_OBJECT, create(solid));
        sync(&mut ws, &store, &cfg, &mut stream);
        let parts = object_translucencies(&ws, ghost).len();
        assert!(parts > 1, "a drudge has {parts} parts");
        assert_eq!(object_translucencies(&ws, ghost), vec![Some(0.5); parts]);
        assert_eq!(
            object_translucencies(&ws, drudge),
            vec![None; parts],
            "the control"
        );

        // The same object again, naming no translucency, is not described again.
        send(
            &mut stream,
            Opcode::ITEM_CREATE_OBJECT,
            create(ghostly(None)),
        );
        sync(&mut ws, &store, &cfg, &mut stream);
        assert_eq!(
            object_translucencies(&ws, ghost),
            vec![Some(0.5); parts],
            "sent again"
        );

        // A new appearance is put on the body it has, and it is still translucent.
        let dressed = dereth_protocol::write_body(&ItemObjDescEvent {
            id: ghost,
            objdesc: dereth_protocol::types::ObjDesc::default(),
            timestamps: dereth_protocol::types::PhysicsEventStamp::default(),
        })
        .expect("encode");
        send(&mut stream, Opcode::ITEM_OBJ_DESC_EVENT, dressed);
        sync(&mut ws, &store, &cfg, &mut stream);
        assert_eq!(
            object_translucencies(&ws, ghost),
            vec![Some(0.5); parts],
            "dressed again"
        );

        // An update describes it afresh, and one naming no translucency makes it solid.
        send(
            &mut stream,
            Opcode::ITEM_UPDATE_OBJECT,
            update(ghostly(Some(0.25))),
        );
        sync(&mut ws, &store, &cfg, &mut stream);
        assert_eq!(
            object_translucencies(&ws, ghost),
            vec![Some(0.25); parts],
            "updated"
        );
        send(
            &mut stream,
            Opcode::ITEM_UPDATE_OBJECT,
            update(ghostly(None)),
        );
        sync(&mut ws, &store, &cfg, &mut stream);
        assert_eq!(
            object_translucencies(&ws, ghost),
            vec![None; parts],
            "made solid"
        );
    }

    /// Behaviour: rendering.translucency.the-camera-never-draws-the-body-more-solid-than-the-server-made-it
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn the_cameras_body_fade_starts_and_ends_at_the_translucency_the_server_gave_the_player() {
        let (store, cfg, mut ws) = holtburg();
        let at = ws.character.as_ref().expect("a body").position();
        let mut stream = ObjectStream::new();
        let me = ObjectId(0x5000_0001);
        stream.world.set_player(me);
        let mine = described(me, (HUMAN, HUMAN_MOTIONS), at, 0.0, Some(0.3));
        let create = dereth_protocol::write_body(&ItemCreateObject(mine)).expect("encode");
        send(&mut stream, Opcode::ITEM_CREATE_OBJECT, create);
        sync(&mut ws, &store, &cfg, &mut stream);
        let body =
            |ws: &WorldState| translucencies(&ws.character.as_ref().expect("a body").driver());
        let parts = body(&ws).len();
        assert!(parts > 1, "a body has {parts} parts");
        assert_eq!(body(&ws), vec![Some(0.3); parts], "described");

        let fade = |ws: &mut WorldState, t: f32| {
            ws.character
                .as_mut()
                .expect("a body")
                .camera
                .player_translucency = t;
            crate::world_step::apply_camera_translucency(ws, &cfg);
        };
        fade(&mut ws, 0.6);
        assert_eq!(
            body(&ws),
            vec![Some(0.6); parts],
            "closing in fades it further"
        );
        fade(&mut ws, 0.1);
        assert_eq!(
            body(&ws),
            vec![Some(0.3); parts],
            "never below the server's"
        );
        fade(&mut ws, 0.0);
        assert_eq!(
            body(&ws),
            vec![Some(0.3); parts],
            "pulling out returns it to the server's"
        );
        // Made again as another body, with nothing said of its parts: the new parts are as
        // see-through as the body.
        let other = described(me, (DRUDGE, DRUDGE_MOTIONS), at, 0.0, Some(0.3));
        let update = dereth_protocol::write_body(&ItemUpdateObject(other)).expect("encode");
        send(&mut stream, Opcode::ITEM_UPDATE_OBJECT, update);
        sync(&mut ws, &store, &cfg, &mut stream);
        let its = body(&ws).len();
        assert_ne!(its, parts, "premise: another body");
        assert_eq!(
            body(&ws),
            vec![Some(0.3); its],
            "made again as another body"
        );
        let mine = described(me, (HUMAN, HUMAN_MOTIONS), at, 0.0, None);
        let update = dereth_protocol::write_body(&ItemUpdateObject(mine)).expect("encode");
        send(&mut stream, Opcode::ITEM_UPDATE_OBJECT, update);
        sync(&mut ws, &store, &cfg, &mut stream);
        assert_eq!(body(&ws), vec![None; parts], "described afresh with none");
    }

    /// Two players of another world, under network stand-in ids; a monster a server numbered in
    /// the same block; and a creature of this world.
    const VISITOR: ObjectId = ObjectId(0x6000_0011);
    const SEE_THROUGH_VISITOR: ObjectId = ObjectId(0x6000_0012);
    const MONSTER: ObjectId = ObjectId(0x6000_0014);
    const NEIGHBOUR: ObjectId = ObjectId(0x8300_0211);

    /// `create` for a creature named `name` with the public description's `flags`.
    fn creature(mut create: ObjectCreatePayload, name: &str, flags: u32) -> ObjectCreatePayload {
        create.wdesc.name = name.into();
        create.wdesc.bitfield = flags;
        create.wdesc.obj_type = dereth_rules::weenie::item_type::CREATURE;
        create
    }

    /// `create` for a player of another world: a player, named with their address.
    fn visiting(create: ObjectCreatePayload) -> ObjectCreatePayload {
        creature(
            create,
            "Bob@coldeve",
            dereth_rules::weenie::bitfield::PLAYER,
        )
    }

    /// `create` for a monster.
    fn attackable(create: ObjectCreatePayload) -> ObjectCreatePayload {
        creature(
            create,
            "Drudge Prowler",
            dereth_rules::weenie::bitfield::ATTACKABLE,
        )
    }

    /// Choose how players of other worlds are drawn, as the options page does.
    fn choose(look: dereth_client_contract::options::other_worlds::Look) {
        use dereth_client_contract::options::{other_worlds, store};
        if !store::is_registered(other_worlds::PLAYERS_OF_OTHER_WORLDS) {
            store::init();
        }
        assert!(store::set_value(
            other_worlds::PLAYERS_OF_OTHER_WORLDS,
            dereth_client_contract::PrefValue::Int(look.value())
        ));
    }

    /// One frame of the world with no device: objects advanced and placed, and what each holds
    /// hung on it.
    fn step(
        ws: &mut WorldState,
        residency: &mut crate::world_build::BlockResidency,
        cfg: &SceneConfig,
        now: f64,
    ) {
        crate::world_step::update(
            ws,
            residency,
            cfg,
            crate::camera::CameraInput::default(),
            crate::character::CharacterInput::default(),
            dereth_primitives::LocalTime(now),
            1.0 / 30.0,
            &mut crate::world_step::StepCounters::default(),
        );
    }

    /// Faded draws a player of another world see-through on every part, by half or by what the
    /// world gave it if that is more, and never touches anyone else; Solid gives back what the
    /// world gave, solid where it gave nothing.
    ///
    /// Behaviour: presentation.other-worlds.faded-draws-them-see-through-never-more-solid-than-the-world-made-them
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn faded_draws_a_player_of_another_world_half_see_through_and_solid_gives_back_the_world_s() {
        use dereth_client_contract::options::other_worlds::{Look, FADED_TRANSLUCENCY};
        let (store, cfg, mut ws) = holtburg();
        let at = ws.character.as_ref().expect("a body").position();
        let mut stream = ObjectStream::new();
        let create = |p| dereth_protocol::write_body(&ItemCreateObject(p)).expect("encode");
        let body = |id, east, t| described(id, (DRUDGE, DRUDGE_MOTIONS), at, east, t);
        for d in [
            visiting(body(VISITOR, 3.0, None)),
            visiting(body(SEE_THROUGH_VISITOR, 6.0, Some(0.8))),
            attackable(body(NEIGHBOUR, 9.0, None)),
            attackable(body(MONSTER, 12.0, None)),
        ] {
            send(&mut stream, Opcode::ITEM_CREATE_OBJECT, create(d));
        }
        choose(Look::Faded);
        sync(&mut ws, &store, &cfg, &mut stream);
        let parts = object_translucencies(&ws, VISITOR).len();
        assert!(parts > 1, "a drudge has {parts} parts");
        assert_eq!(
            object_translucencies(&ws, VISITOR),
            vec![Some(FADED_TRANSLUCENCY); parts],
            "faded"
        );
        assert_eq!(
            object_translucencies(&ws, SEE_THROUGH_VISITOR),
            vec![Some(0.8); parts],
            "never more solid than the world made it"
        );
        for id in [NEIGHBOUR, MONSTER] {
            assert_eq!(
                object_translucencies(&ws, id),
                vec![None; parts],
                "{id:?}, a creature of this world"
            );
        }
        // A fade an animation runs on it stops at the faded amount, not at solid.
        ws.objects[&VISITOR]
            .sim
            .driver
            .borrow_mut()
            .set_translucency_internal(0.0);
        assert_eq!(
            object_translucencies(&ws, VISITOR),
            vec![Some(FADED_TRANSLUCENCY); parts],
            "the floor"
        );

        choose(Look::Solid);
        sync(&mut ws, &store, &cfg, &mut stream);
        assert_eq!(
            object_translucencies(&ws, VISITOR),
            vec![None; parts],
            "solid again"
        );
        assert_eq!(
            object_translucencies(&ws, SEE_THROUGH_VISITOR),
            vec![Some(0.8); parts],
            "as the world made it"
        );
        dereth_client_contract::options::store::clear();
    }

    /// An object that stops being a player of another world while it is faded or hidden is given
    /// back as the world described it, on the body it has, though no player of another world is
    /// left in the world.
    ///
    /// Behaviour: presentation.other-worlds.faded-draws-them-see-through-never-more-solid-than-the-world-made-them
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn one_no_longer_a_player_of_another_world_is_given_back_as_the_world_described_it() {
        use dereth_client_contract::options::other_worlds::{Look, FADED_TRANSLUCENCY};
        let (store, cfg, _) = holtburg();
        let create = |p| dereth_protocol::write_body(&ItemCreateObject(p)).expect("encode");
        for look in [Look::Faded, Look::Hidden] {
            let (mut ws, mut residency) =
                crate::world_build::load(&store, &cfg).expect("the world loads");
            let at = ws.character.as_ref().expect("a body").position();
            let mut stream = ObjectStream::new();
            let body = || described(VISITOR, (DRUDGE, DRUDGE_MOTIONS), at, 3.0, None);
            let mut now = 1.0;
            let mut frame = |ws: &mut WorldState, stream: &mut ObjectStream, d| {
                send(stream, Opcode::ITEM_CREATE_OBJECT, create(d));
                sync(ws, &store, &cfg, stream);
                now += 1.0 / 30.0;
                step(ws, &mut residency, &cfg, now);
            };
            choose(look);
            frame(&mut ws, &mut stream, visiting(body()));
            let parts = object_translucencies(&ws, VISITOR).len();
            let theirs = &ws.objects[&VISITOR];
            assert_eq!(theirs.other_world, Some(look));
            assert_eq!(theirs.drawn, look == Look::Faded, "{look:?}");
            if look == Look::Faded {
                assert_eq!(
                    object_translucencies(&ws, VISITOR),
                    vec![Some(FADED_TRANSLUCENCY); parts]
                );
            }
            let driver = Rc::clone(&theirs.sim.driver);

            // Described again where it stands, as a monster.
            frame(&mut ws, &mut stream, attackable(body()));
            let monster = &ws.objects[&VISITOR];
            assert!(Rc::ptr_eq(&driver, &monster.sim.driver), "the body it has");
            assert_eq!(monster.other_world, None, "{look:?}");
            assert!(monster.drawn, "{look:?}");
            assert_eq!(
                object_translucencies(&ws, VISITOR),
                vec![None; parts],
                "{look:?}"
            );
            assert!(!ws.other_worlds_drawn, "none left to look after");
        }
        dereth_client_contract::options::store::clear();
    }

    /// Hidden keeps a player of another world out of the picture, off the radar and out of
    /// selection's reach, and lets go of one already selected, while what it says is still
    /// heard at the range it would be heard at; a creature of this world is untouched, and so is
    /// a monster the server numbered in the same block. Solid brings it all back.
    ///
    /// Behaviour: presentation.other-worlds.hidden-leaves-them-out-of-the-picture-the-radar-and-selection
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn hidden_keeps_a_player_of_another_world_out_of_the_picture_the_radar_and_selection() {
        use dereth_client_contract::options::other_worlds::Look;
        let (store, cfg, _) = holtburg();
        let (mut ws, mut residency) =
            crate::world_build::load(&store, &cfg).expect("the world loads");
        let at = ws.character.as_ref().expect("a body").position();
        let mut stream = ObjectStream::new();
        let create = |p| dereth_protocol::write_body(&ItemCreateObject(p)).expect("encode");
        let body = |id, east| described(id, (DRUDGE, DRUDGE_MOTIONS), at, east, None);
        for d in [
            visiting(body(VISITOR, 3.0)),
            attackable(body(NEIGHBOUR, 6.0)),
            attackable(body(MONSTER, 9.0)),
        ] {
            send(&mut stream, Opcode::ITEM_CREATE_OBJECT, create(d));
        }
        let viewer = crate::hud::ViewerFrame {
            position: at,
            heading_degrees: 0.0,
        };
        let mut hud = crate::hud::Hud::default();
        let mut inter = crate::interaction::Interaction::default();
        let mut now = 1.0;
        let mut frame =
            |ws: &mut WorldState, stream: &mut ObjectStream, hud: &mut crate::hud::Hud| {
                sync(ws, &store, &cfg, stream);
                now += 1.0 / 30.0;
                step(ws, &mut residency, &cfg, now);
                hud.sync(stream, Some(viewer));
            };
        let listed = |hud: &crate::hud::Hud, id| hud.radar.iter().any(|e| e.id == id);
        let reachable = |stream: &ObjectStream, id| {
            crate::selection_geometry::SceneSelectionPhysics::new(Some(&at), stream)
                .get(id)
                .is_some()
        };
        let select = |stream: &mut ObjectStream, id| {
            stream
                .world
                .set_selected_object(Some(id), false, &mut dereth_client_model::NullSink);
        };

        frame(&mut ws, &mut stream, &mut hud);
        select(&mut stream, VISITOR);
        for id in [VISITOR, NEIGHBOUR, MONSTER] {
            assert!(ws.server_object_frame(id).is_some(), "{id:?} drawn");
            assert!(listed(&hud, id), "{id:?} in the radar's list");
            assert!(reachable(&stream, id), "{id:?} selectable");
        }

        choose(Look::Hidden);
        // Another comes as the choice is made. A frame is drawn once the server's messages are
        // taken in, before anything is next placed, and even that one shows neither.
        let newcomer = ObjectId(0x6000_0016);
        let arrival = create(visiting(body(newcomer, 12.0)));
        send(&mut stream, Opcode::ITEM_CREATE_OBJECT, arrival);
        sync(&mut ws, &store, &cfg, &mut stream);
        for id in [VISITOR, newcomer] {
            assert!(ws.objects.contains_key(&id), "{id:?} is in the world");
            assert_eq!(ws.server_object_frame(id), None, "{id:?} at once");
        }
        frame(&mut ws, &mut stream, &mut hud);
        inter.let_go_of_a_hidden_selection(&mut stream.world);
        let visitor = &ws.objects[&VISITOR];
        assert!(visitor.hidden() && !visitor.drawn, "not drawn");
        assert_eq!(ws.server_object_draw_cell(VISITOR), None, "in no cell");
        assert_eq!(
            ws.server_object_frame(VISITOR),
            None,
            "nothing for a click to find"
        );
        assert_eq!(ws.name_top(VISITOR), None, "nowhere for a name to stand");
        assert!(!listed(&hud, VISITOR), "off the radar");
        assert!(
            !reachable(&stream, VISITOR),
            "out of the selection keys' reach"
        );
        assert_eq!(stream.world.selected, None, "let go of");
        assert!(
            hud.speaker_distance(VISITOR).is_some(),
            "still heard where it stands"
        );
        for id in [NEIGHBOUR, MONSTER] {
            assert!(ws.server_object_frame(id).is_some(), "{id:?}");
            assert!(ws.server_object_draw_cell(id).is_some(), "{id:?}");
            assert!(listed(&hud, id), "{id:?}");
            assert!(reachable(&stream, id), "{id:?}");
            select(&mut stream, id);
            inter.let_go_of_a_hidden_selection(&mut stream.world);
            assert_eq!(stream.world.selected, Some(id), "kept");
        }

        choose(Look::Solid);
        frame(&mut ws, &mut stream, &mut hud);
        assert!(ws.server_object_frame(VISITOR).is_some(), "drawn again");
        assert!(listed(&hud, VISITOR), "on the radar again");
        assert!(reachable(&stream, VISITOR), "selectable again");
        dereth_client_contract::options::store::clear();
    }

    /// Hidden keeps the effects of a player of another world from the player: the particles and
    /// the sound of a spell that fizzles on them, while the same spell on a creature of this
    /// world, and on a monster the server numbered in the same block, is seen and heard. Solid
    /// gives them back.
    ///
    /// Behaviour: presentation.other-worlds.hidden-leaves-them-out-of-the-picture-the-radar-and-selection
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_hidden_player_of_another_world_s_effects_are_neither_seen_nor_heard() {
        use dereth_client_contract::options::other_worlds::Look;
        // A script a player's script table has, which starts one emitter and one sound at once.
        const FIZZLE: i32 = 0x51;
        const PLAYER_SOUND_TABLE: u32 = 0x2000_0001;
        let (store, cfg, _) = holtburg();
        let (mut ws, mut residency) =
            crate::world_build::load(&store, &cfg).expect("the world loads");
        let at = ws.character.as_ref().expect("a body").position();
        let mut stream = ObjectStream::new();
        let body = |id, east| {
            let mut d = described(id, (HUMAN, HUMAN_MOTIONS), at, east, None);
            d.physicsdesc.bitfield |= flags::PETABLE | flags::STABLE;
            d.physicsdesc.phstable_id = Some(PLAYER_SCRIPT_TABLE);
            d.physicsdesc.stable_id = Some(PLAYER_SOUND_TABLE);
            d
        };
        for d in [
            visiting(body(VISITOR, 3.0)),
            attackable(body(NEIGHBOUR, 6.0)),
            attackable(body(MONSTER, 9.0)),
        ] {
            let body = dereth_protocol::write_body(&ItemCreateObject(d)).expect("encode");
            send(&mut stream, Opcode::ITEM_CREATE_OBJECT, body);
        }
        let mut now = 1.0;
        // Each of them fizzles, and a moment passes: whose sound was heard, and whose particles
        // are in a cell that is drawn.
        let mut fizzle = |ws: &mut WorldState, stream: &mut ObjectStream| {
            ws.pending_sound.clear();
            for id in [VISITOR, NEIGHBOUR, MONSTER] {
                let script = dereth_protocol::objects::EffectsPlayScriptType {
                    id,
                    script_type: FIZZLE,
                    intensity: 0.5,
                };
                let body = dereth_protocol::write_body(&script).expect("encode");
                send(stream, Opcode::EFFECTS_PLAY_SCRIPT_TYPE, body);
            }
            for _ in 0..3 {
                sync(ws, &store, &cfg, stream);
                now += 1.0 / 30.0;
                step(ws, &mut residency, &cfg, now);
            }
            [VISITOR, NEIGHBOUR, MONSTER].map(|id| {
                let o = &ws.objects[&id];
                assert!(!o.sim.driver.borrow().particles.is_empty(), "{id:?} emits");
                let heard = ws.pending_sound.iter().any(|s| match s {
                    crate::audio::SoundTrigger::Table { at, .. } => *at == o.frame.origin,
                    _ => false,
                });
                (heard, ws.object_draw_cell(o).is_some())
            })
        };
        let both = (true, true);
        assert_eq!(fizzle(&mut ws, &mut stream), [both; 3], "solid");
        choose(Look::Hidden);
        assert_eq!(
            fizzle(&mut ws, &mut stream),
            [(false, false), both, both],
            "hidden"
        );
        choose(Look::Solid);
        assert_eq!(fizzle(&mut ws, &mut stream), [both; 3], "solid again");
        dereth_client_contract::options::store::clear();
    }

    /// A line of sight a plugin asks for with creatures in the way goes past a player of another
    /// world, whom nothing cast or shot stops at, and is blocked by the monster behind one, though
    /// the server numbered it in the same block, and by a person of this world.
    ///
    /// Behaviour: plugins.nav.lines-of-sight-to-many-targets-stop-at-walls-doors-and-creatures-when-asked
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_plugin_s_line_of_sight_goes_past_a_player_of_another_world_and_stops_at_a_monster() {
        use crate::frame_hook::{Places, SightAsk, StreamPlaces};
        let person = |d| creature(d, "Ann", dereth_rules::weenie::bitfield::PLAYER);
        let (store, cfg, ws) = holtburg();
        let at = ws.character.as_ref().expect("a body").position();
        let standing = |id, east| described(id, (HUMAN, HUMAN_MOTIONS), at, east, None);
        for behind in [
            attackable(standing(MONSTER, 6.0)),
            person(standing(NEIGHBOUR, 6.0)),
        ] {
            let (mut ws, _) = crate::world_build::load(&store, &cfg).expect("the world loads");
            let mut stream = ObjectStream::new();
            let id = behind.id;
            for d in [visiting(standing(VISITOR, 3.0)), behind] {
                let body = dereth_protocol::write_body(&ItemCreateObject(d)).expect("encode");
                send(&mut stream, Opcode::ITEM_CREATE_OBJECT, body);
            }
            let body = ws.character.as_mut().expect("a body");
            stream.sync_physics_at(&store, &mut body.world, LocalTime(1.0));
            let place = |east: f32| {
                let mut p = at;
                p.frame.origin.x += east;
                p.frame.origin.z += 1.0;
                p
            };
            let sight = crate::sight::Sight::new(&mut body.world, body.handle);
            let places = StreamPlaces {
                player: Some(at),
                objects: &stream,
                autorun: false,
                sight: Some(&sight),
            };
            let look = |east| {
                let ask = SightAsk {
                    creatures: true,
                    ..SightAsk::default()
                };
                places
                    .sight_detail(&place(0.0), &place(east), &ask)
                    .map(|seen| (seen.clear, seen.object))
            };
            assert_eq!(look(4.5), Some((true, None)), "past the visitor");
            assert_eq!(look(9.0), Some((false, Some(id))), "at the one behind");
        }
    }

    /// What a line from the camera meets is in plain sight over open ground and past a person. It
    /// is not through the ground, nor behind a shut door, which is in plain sight itself.
    ///
    /// Behaviour: presentation.other-worlds.a-click-goes-through-them-to-what-is-behind
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn the_camera_sees_past_a_person_and_not_through_the_ground_or_a_shut_door() {
        use dereth_primitives::frame::V3 as _;
        const SHUT_DOOR: (u32, u32) = (0x0200_024F, 0x0900_0016);
        const DOOR: ObjectId = ObjectId(0x7000_0001);
        // Reports what runs into it, by its own shape.
        const SOLID: u32 = 0x0001_0008;
        let (store, _, mut ws) = holtburg();
        let body = ws.character.as_mut().expect("a body");
        let at = body.position();
        let mut stream = ObjectStream::new();
        let ann = creature(
            described(NEIGHBOUR, (HUMAN, HUMAN_MOTIONS), at, 2.0, None),
            "Ann",
            dereth_rules::weenie::bitfield::PLAYER,
        );
        // Three metres wide, seen from its side.
        let mut door = described(DOOR, SHUT_DOOR, at, 6.0, None);
        door.physicsdesc.state = SOLID;
        for d in [ann, door] {
            let body = dereth_protocol::write_body(&ItemCreateObject(d)).expect("encode");
            send(&mut stream, Opcode::ITEM_CREATE_OBJECT, body);
        }
        stream.sync_physics_at(&store, &mut body.world, LocalTime(1.0));
        let feet = body.render_frame_of(at).origin;
        let from_feet = |east, up| feet.add(Vec3::new(east, 0.0, up));
        ws.camera.position = from_feet(0.0, 1.5);
        let sees = |id, east, up| ws.in_sight_of_the_camera(id, from_feet(east, up));
        assert!(sees(MONSTER, 3.0, 1.0), "past Ann");
        assert!(!sees(MONSTER, 3.0, -1.0), "through the ground");
        assert!(!sees(MONSTER, 9.0, 1.0), "behind the door");
        assert!(sees(DOOR, 6.0, 1.0), "the door itself");
        ws.character = None;
        assert!(
            ws.in_sight_of_the_camera(MONSTER, from_feet(3.0, -1.0)),
            "with no body, nothing can be told"
        );
    }

    /// A line from the camera is looked along from where the camera is, also where the camera
    /// stands across a landblock's edge from the player and its place is counted from the player's
    /// block: it sees what it would see counted from its own block, over the ground and not through
    /// it.
    ///
    /// Behaviour: presentation.other-worlds.a-click-goes-through-them-to-what-is-behind
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_camera_across_a_landblock_edge_looks_from_where_it_is() {
        let (_, _, mut ws) = holtburg();
        let body = ws.character.as_mut().expect("a body");
        let at = body.position();
        let (world, mover) = (&body.world, body.handle);
        // `east` metres east of the block's west edge, `up` over the ground there, counted from
        // the player's block, and the same place counted from the block it is in.
        let edge = |east: f32, up: f32| {
            let mut counted = at;
            counted.frame.origin.x = east;
            let mut own = counted;
            assert!(dereth_physics::landdefs::adjust_to_outside(
                &mut own.cell,
                &mut own.frame.origin
            ));
            let ground = world.terrain_height_at(&own).expect("ground");
            counted.frame.origin.z = ground + up;
            own.frame.origin.z = ground + up;
            (counted, own)
        };
        let sees = |from: &Position, to: &Position| {
            crate::sight::in_plain_sight(world, mover, from, to, MONSTER)
        };
        let (camera, camera_own) = edge(-3.0, 1.5);
        assert_ne!(
            camera.cell.landblock(),
            camera_own.cell.landblock(),
            "premise"
        );
        let start = crate::sight::placed(world, &camera);
        assert_eq!(start.cell, camera_own.cell, "where the line starts");
        let off = dereth_physics::math::distance(&start, &camera_own);
        assert!(off < 1e-3, "{off} m from the camera");
        for (up, seen) in [(1.0, None), (20.0, Some(true)), (-3.0, Some(false))] {
            let (_, target) = edge(4.0, up);
            let from_its_block = sees(&camera_own, &target);
            assert_eq!(sees(&camera, &target), from_its_block, "{up} m up");
            if let Some(seen) = seen {
                assert_eq!(from_its_block, seen, "{up} m up");
            }
        }
    }

    /// One of the few setups whose record carries a script table of its own, and that table.
    const SETUP_WITH_A_SCRIPT_TABLE: u32 = 0x0200_0271;
    const ITS_SCRIPT_TABLE: DataId = DataId(0x3400_0005);
    /// The script table a world names for a player's body.
    const PLAYER_SCRIPT_TABLE: u32 = 0x3400_0004;

    /// The script table an object plays its effects from is the one its description names, or
    /// none: a description naming none, or a zero, leaves it with no table even when its setup
    /// carries one, and neither a new appearance, which is put on the body it has, nor a fresh
    /// description, which builds it again, brings the setup's back.
    ///
    /// Behaviour: objects.description.a-create-naming-no-script-table-leaves-the-object-none
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_create_naming_no_script_table_leaves_none_even_where_the_setup_has_one() {
        let (store, cfg, mut ws) = holtburg();
        let assets = DatAnimAssets::new(Arc::clone(&store));
        let setup =
            dereth_animation::data::AnimAssets::setup(&assets, DataId(SETUP_WITH_A_SCRIPT_TABLE))
                .expect("the setup decodes");
        assert_eq!(
            setup.default_phs_table,
            Some(ITS_SCRIPT_TABLE),
            "the oracle"
        );
        let at = ws.character.as_ref().expect("a body").position();
        let mut stream = ObjectStream::new();
        let (none, zero, named) = (
            ObjectId(0x8300_0301),
            ObjectId(0x8300_0302),
            ObjectId(0x8300_0303),
        );
        for (id, east, table) in [
            (none, 3.0, None),
            (zero, 5.0, Some(0)),
            (named, 7.0, Some(PLAYER_SCRIPT_TABLE)),
        ] {
            let mut d = described(id, (SETUP_WITH_A_SCRIPT_TABLE, 0), at, east, None);
            if let Some(t) = table {
                d.physicsdesc.bitfield |= flags::PETABLE;
                d.physicsdesc.phstable_id = Some(t);
            }
            let body = dereth_protocol::write_body(&ItemCreateObject(d)).expect("encode");
            send(&mut stream, Opcode::ITEM_CREATE_OBJECT, body);
        }
        sync(&mut ws, &store, &cfg, &mut stream);
        let table = |ws: &WorldState, id: ObjectId| {
            ws.objects
                .get(&id)
                .expect("the object is made")
                .sim
                .driver
                .borrow()
                .script_table
        };
        assert_eq!(table(&ws, none), None, "named none");
        assert_eq!(table(&ws, zero), None, "named a zero");
        assert_eq!(
            table(&ws, named),
            Some(DataId(PLAYER_SCRIPT_TABLE)),
            "named one"
        );

        // A new appearance is put on the body it has, still with no table.
        let before = Rc::clone(&ws.objects[&none].sim.driver);
        let dressed = dereth_protocol::write_body(&ItemObjDescEvent {
            id: none,
            objdesc: dereth_protocol::types::ObjDesc::default(),
            timestamps: dereth_protocol::types::PhysicsEventStamp::default(),
        })
        .expect("encode");
        send(&mut stream, Opcode::ITEM_OBJ_DESC_EVENT, dressed);
        sync(&mut ws, &store, &cfg, &mut stream);
        assert!(
            Rc::ptr_eq(&before, &ws.objects[&none].sim.driver),
            "the body it has"
        );
        assert_eq!(table(&ws, none), None, "dressed again");

        // A fresh description builds it again, still with no table.
        let again = described(none, (SETUP_WITH_A_SCRIPT_TABLE, 0), at, 3.0, None);
        let again = dereth_protocol::write_body(&ItemUpdateObject(again)).expect("encode");
        send(&mut stream, Opcode::ITEM_UPDATE_OBJECT, again);
        sync(&mut ws, &store, &cfg, &mut stream);
        assert!(
            !Rc::ptr_eq(&before, &ws.objects[&none].sim.driver),
            "built again"
        );
        assert_eq!(table(&ws, none), None, "described again");
    }

    /// A weapon's setup and where a hand holds it: the right hand, as in combat.
    const WEAPON: u32 = 0x0200_1713;
    const RIGHT_HAND: u32 = 1;
    const RIGHT_HAND_COMBAT: u32 = 1;

    /// A create for `id`, a `setup` held by `holder` in its right hand, as a world sends what a
    /// creature holds: the holder's place, a parent and how it is held.
    fn held_by(
        id: ObjectId,
        setup: u32,
        holder: ObjectId,
        at: Position,
        east: f32,
    ) -> ObjectCreatePayload {
        let o = at.frame.origin;
        ObjectCreatePayload {
            id,
            physicsdesc: dereth_protocol::types::PhysicsDesc {
                bitfield: flags::POSITION | flags::SETUP | flags::PARENT | flags::ANIMFRAME,
                setup_id: Some(setup),
                parent: Some((holder, RIGHT_HAND)),
                animframe_id: Some(RIGHT_HAND_COMBAT),
                position: Some(dereth_protocol::types::PositionWire {
                    objcell_id: at.cell.0,
                    frame: dereth_protocol::types::Frame {
                        origin: Vec3::new(o.x + east, o.y, o.z).into(),
                        orientation: dereth_primitives::Quat::IDENTITY.into(),
                    },
                }),
                timestamps: dereth_protocol::types::PhysicsTimestamps {
                    instance: 1,
                    ..dereth_protocol::types::PhysicsTimestamps::default()
                },
                ..dereth_protocol::types::PhysicsDesc::default()
            },
            ..Default::default()
        }
    }

    /// What a player of another world holds is drawn on its hand as anything held is, and goes
    /// faded and hidden with its holder, whatever its id, while what a creature of this world
    /// holds, one the server numbered in the same block among them, is drawn as it always was.
    /// Solid gives it all back.
    ///
    /// Behaviour: presentation.other-worlds.what-they-hold-is-drawn-and-chosen-as-they-are
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn what_a_player_of_another_world_holds_is_drawn_faded_and_hidden_with_its_holder() {
        use dereth_client_contract::options::other_worlds::{Look, FADED_TRANSLUCENCY};
        let (store, cfg, _) = holtburg();
        let (mut ws, mut residency) =
            crate::world_build::load(&store, &cfg).expect("the world loads");
        let at = ws.character.as_ref().expect("a body").position();
        // With the dat, so a holder's setup is known when what it holds is attached.
        let mut stream = ObjectStream::with_store(Arc::clone(&store));
        let create = |p| dereth_protocol::write_body(&ItemCreateObject(p)).expect("encode");
        // A wand under an id from the block a world numbers held objects from, a staff under an
        // ordinary one, and the sword and the club of two creatures of this world, the club's id
        // and its holder's in the network's block.
        let (wand, staff, sword, club) = (
            ObjectId(0x6F00_0001),
            ObjectId(0x8300_0221),
            ObjectId(0x8300_0222),
            ObjectId(0x6000_0015),
        );
        let second = ObjectId(0x6000_0013);
        let body = |id, east| described(id, (HUMAN, HUMAN_MOTIONS), at, east, None);
        for d in [
            visiting(body(VISITOR, 3.0)),
            visiting(body(second, 5.0)),
            attackable(body(NEIGHBOUR, 7.0)),
            attackable(body(MONSTER, 9.0)),
        ] {
            send(&mut stream, Opcode::ITEM_CREATE_OBJECT, create(d));
        }
        for (id, holder, east) in [
            (wand, VISITOR, 3.0),
            (staff, second, 5.0),
            (sword, NEIGHBOUR, 7.0),
            (club, MONSTER, 9.0),
        ] {
            send(
                &mut stream,
                Opcode::ITEM_CREATE_OBJECT,
                create(held_by(id, WEAPON, holder, at, east)),
            );
        }
        let mut now = 1.0;
        let mut frame = |ws: &mut WorldState, stream: &mut ObjectStream| {
            sync(ws, &store, &cfg, stream);
            now += 1.0 / 30.0;
            step(ws, &mut residency, &cfg, now);
        };

        frame(&mut ws, &mut stream);
        for (id, holder, theirs) in [
            (wand, VISITOR, true),
            (staff, second, true),
            (sword, NEIGHBOUR, false),
            (club, MONSTER, false),
        ] {
            let o = &ws.objects[&id];
            assert_eq!(o.sim.parent, Some((holder, RIGHT_HAND)), "{id:?} held");
            assert_eq!(o.sim.position, None, "{id:?} has no place of its own");
            assert!(o.drawn && !o.hidden(), "{id:?} drawn in its holder's hand");
            assert!(ws.server_object_frame(id).is_some(), "{id:?} has a place");
            assert_eq!(o.other_world, theirs.then_some(Look::Solid), "{id:?}");
        }
        let parts = object_translucencies(&ws, wand).len();
        assert!(parts > 0, "a weapon has parts");

        choose(Look::Faded);
        frame(&mut ws, &mut stream);
        for id in [wand, staff] {
            assert_eq!(
                object_translucencies(&ws, id),
                vec![Some(FADED_TRANSLUCENCY); parts],
                "{id:?} faded with its holder"
            );
        }
        for id in [sword, club] {
            assert_eq!(object_translucencies(&ws, id), vec![None; parts], "{id:?}");
        }

        choose(Look::Hidden);
        frame(&mut ws, &mut stream);
        for id in [wand, staff] {
            let o = &ws.objects[&id];
            assert!(o.hidden() && !o.drawn, "{id:?} hidden with its holder");
            assert_eq!(ws.server_object_frame(id), None, "{id:?}: nothing to click");
            assert_eq!(ws.server_object_draw_cell(id), None, "{id:?}: in no cell");
        }
        for id in [sword, club] {
            assert!(ws.objects[&id].drawn, "{id:?} still drawn");
        }

        choose(Look::Solid);
        frame(&mut ws, &mut stream);
        for id in [wand, staff] {
            let o = &ws.objects[&id];
            assert!(o.drawn && !o.hidden(), "{id:?} drawn again");
            assert_eq!(object_translucencies(&ws, id), vec![None; parts], "{id:?}");
        }
        dereth_client_contract::options::store::clear();
    }
}

#[cfg(test)]
mod weenie_tests {
    //! Behaviour: none (experimental hi-fi art packs)
    use super::*;
    use dereth_primitives::{LocalTime, Position};
    use dereth_protocol::types::{physicsdesc::flags, PhysicsDesc, PublicWeenieDesc};

    /// Where an object the server makes is: standing at a place, or held by another at one of its
    /// holding locations.
    enum Place {
        At(Position),
        Held(ObjectId),
    }

    /// The server making `id`, a drudge's setup, from the weenie `pwd` describes, at `place`.
    fn create(stream: &mut ObjectStream, id: ObjectId, pwd: PublicWeenieDesc, place: &Place) {
        let mut physicsdesc = PhysicsDesc {
            bitfield: flags::SETUP,
            setup_id: Some(0x0200_07DD),
            timestamps: dereth_protocol::types::PhysicsTimestamps {
                instance: 1,
                ..dereth_protocol::types::PhysicsTimestamps::default()
            },
            ..PhysicsDesc::default()
        };
        match place {
            Place::At(at) => {
                physicsdesc.bitfield |= flags::POSITION;
                physicsdesc.position = Some(dereth_protocol::types::PositionWire {
                    objcell_id: at.cell.0,
                    frame: dereth_protocol::types::Frame {
                        origin: at.frame.origin.into(),
                        orientation: at.frame.rotation.into(),
                    },
                });
            }
            Place::Held(holder) => {
                physicsdesc.bitfield |= flags::PARENT;
                physicsdesc.parent = Some((*holder, 1));
            }
        }
        let payload = dereth_protocol::objects::ObjectCreatePayload {
            id,
            physicsdesc,
            wdesc: pwd,
            ..Default::default()
        };
        apply(
            stream,
            dereth_protocol::Opcode::ITEM_CREATE_OBJECT,
            dereth_protocol::write_body(&dereth_protocol::objects::ItemCreateObject(payload)),
        );
    }

    fn apply(
        stream: &mut ObjectStream,
        opcode: dereth_protocol::Opcode,
        body: Result<Vec<u8>, impl std::fmt::Debug>,
    ) {
        stream.apply_event(
            &dereth_client_net::client_session::SessionEvent::WorldObject {
                opcode,
                body: body.expect("encode"),
            },
            LocalTime(1.0),
        );
        stream.world.update_visible_object_list();
    }

    fn creature(wcid: u32) -> PublicWeenieDesc {
        PublicWeenieDesc {
            name: "Skeleton".to_owned(),
            wcid,
            obj_type: 0x10,
            ..PublicWeenieDesc::default()
        }
    }

    /// A missile weapon (or ammunition, `combat_use` 3) shooting `ammo_type`, or thrown whole
    /// where it names none.
    fn missile(combat_use: u8, ammo_type: Option<u16>) -> PublicWeenieDesc {
        use dereth_protocol::types::weeniedesc::header;
        PublicWeenieDesc {
            // The description says which of its fields it carries.
            header: header::COMBAT_USE | ammo_type.map_or(0, |_| header::AMMO_TYPE),
            name: "Missile".to_owned(),
            wcid: 306,
            obj_type: 0x100,
            combat_use: Some(combat_use),
            ammo_type,
            ..PublicWeenieDesc::default()
        }
    }

    /// Holtburg with the player's body standing in it, and where he stands.
    fn holtburg() -> (Arc<RetailDatStore>, SceneConfig, WorldState, Position) {
        let store = Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
            panic!(
                "the retail dats are this test's oracle and they are not under {}",
                dereth_dat::testing::dat_dir().display()
            )
        }));
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            character: true,
            ..SceneConfig::default()
        };
        let (ws, _) = crate::world_build::load(&store, &cfg).expect("the world loads");
        let at = ws.character.as_ref().expect("a body").position();
        (store, cfg, ws, at)
    }

    fn sync(
        store: &Arc<RetailDatStore>,
        cfg: &SceneConfig,
        ws: &mut WorldState,
        s: &mut ObjectStream,
    ) {
        sync_objects(
            ws,
            store,
            cfg,
            s,
            &mut ObjectCounters::default(),
            &mut NoAppearance,
        )
        .expect("the objects are made");
    }

    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn an_object_keeps_the_weenie_its_description_names() {
        let (store, cfg, mut ws, at) = holtburg();
        let mut stream = ObjectStream::new();
        // A weenie with a class id past the short form's, and one whose description names none.
        let (named, unnamed) = (ObjectId(0x8300_0701), ObjectId(0x8300_0702));
        create(&mut stream, named, creature(51_970), &Place::At(at));
        create(&mut stream, unnamed, creature(0), &Place::At(at));
        sync(&store, &cfg, &mut ws, &mut stream);
        assert_eq!(ws.objects[&named].weenie, Some(51_970));
        assert_eq!(ws.objects[&unnamed].weenie, None);
    }

    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_creature_that_has_held_a_launcher_is_marked_for_its_life() {
        let (store, cfg, mut ws, at) = holtburg();
        let mut stream = ObjectStream::with_store(Arc::clone(&store));
        let [archer, late, darter, quiver, plain] =
            [0x0701, 0x0702, 0x0703, 0x0704, 0x0705].map(|n| ObjectId(0x8300_0000 | n));
        for c in [archer, late, darter, quiver, plain] {
            create(&mut stream, c, creature(7), &Place::At(at));
        }
        // A bow made with its holder; a dart, thrown whole, and arrows, ammunition, are no
        // launchers.
        let bow = ObjectId(0x8300_0801);
        create(&mut stream, bow, missile(2, Some(1)), &Place::Held(archer));
        create(
            &mut stream,
            ObjectId(0x8300_0802),
            missile(2, None),
            &Place::Held(darter),
        );
        create(
            &mut stream,
            ObjectId(0x8300_0803),
            missile(3, Some(1)),
            &Place::Held(quiver),
        );
        sync(&store, &cfg, &mut ws, &mut stream);
        let marked = |ws: &WorldState| {
            [archer, late, darter, quiver, plain].map(|c| ws.objects[&c].held_launcher)
        };
        assert_eq!(marked(&ws), [true, false, false, false, false]);
        // A crossbow wielded a frame later marks its holder then.
        create(
            &mut stream,
            ObjectId(0x8300_0804),
            missile(2, Some(2)),
            &Place::Held(late),
        );
        sync(&store, &cfg, &mut ws, &mut stream);
        assert_eq!(marked(&ws), [true, true, false, false, false]);
        // The bow given up: still marked.
        apply(
            &mut stream,
            dereth_protocol::Opcode::ITEM_DELETE_OBJECT,
            dereth_protocol::write_body(&dereth_protocol::objects::ItemDeleteObject {
                id: bow,
                instance_sequence: 1,
            }),
        );
        sync(&store, &cfg, &mut ws, &mut stream);
        assert!(!ws.objects.contains_key(&bow), "the bow is gone");
        assert_eq!(marked(&ws), [true, true, false, false, false]);
    }
}

#[cfg(test)]
mod redress_tests {
    use super::*;
    use dereth_primitives::{LocalTime, Position};
    use dereth_protocol::movement::{InterpretedMotionState, MovementBody};
    use dereth_protocol::objects::{ItemCreateObject, ItemObjDescEvent, ObjectCreatePayload};
    use dereth_protocol::types::{
        physicsdesc::flags, AnimPartChange, ObjDesc, PhysicsDesc, PositionWire, TextureMapChange,
    };
    use dereth_protocol::{Message, Opcode, Writer};

    /// A man of 34 parts, and how he moves.
    const MAN: DataId = DataId(0x0200_0001);
    const MOTIONS: u32 = 0x0900_0001;
    /// Two other parts the data files hold.
    const SLEEVE: u32 = 0x0100_0001;
    const GLOVE: u32 = 0x0100_001C;
    /// The wire's numbers for standing out of combat, walking forward and lying dead.
    const PEACE: u16 = 0x3D;
    const WALKING: u16 = 0x05;
    const DEAD: u16 = 0x11;
    const BODY: ObjectId = ObjectId(0x8300_0901);

    /// What a presentation is told to draw: each body it builds or draws anew, and its look.
    #[derive(Default)]
    struct Drawn(Vec<(ObjectId, ObjDesc)>);

    impl ObjectAppearance for Drawn {
        type Error = std::convert::Infallible;
        fn removed(&mut self, _: &WorldState, _: ObjectId) {}
        fn removals_done(&mut self, _: &WorldState) {}
        fn body_parts_changed(&mut self, _: &WorldState) -> Result<(), Self::Error> {
            Ok(())
        }
        fn object_built(
            &mut self,
            _: &WorldState,
            id: ObjectId,
            setup: DataId,
            objdesc: &ObjDesc,
            _: &MotionDriver,
            _: bool,
        ) -> Result<(), Self::Error> {
            assert_eq!(setup, MAN);
            self.0.push((id, objdesc.clone()));
            Ok(())
        }
        fn creates_done(&mut self, _: &WorldState) {}
    }

    fn swaps(parts: &[(u8, u32)]) -> ObjDesc {
        ObjDesc {
            anim_part_changes: parts
                .iter()
                .map(|&(part_index, part_id)| AnimPartChange {
                    part_index,
                    part_id,
                })
                .collect(),
            ..ObjDesc::default()
        }
    }

    fn pictures(mut look: ObjDesc, maps: &[(u8, u32, u32)]) -> ObjDesc {
        look.texture_changes = maps
            .iter()
            .map(|&(part_index, old_tex_id, new_tex_id)| TextureMapChange {
                part_index,
                old_tex_id,
                new_tex_id,
            })
            .collect();
        look
    }

    fn apply<M: Message>(stream: &mut ObjectStream, opcode: Opcode, m: &M) {
        stream.apply_event(
            &dereth_client_net::client_session::SessionEvent::WorldObject {
                opcode,
                body: dereth_protocol::write_body(m).expect("encodes"),
            },
            LocalTime(1.0),
        );
        stream.world.update_visible_object_list();
    }

    /// The server making a man at `at` doing `command`, or carried by nobody and nowhere.
    fn create(stream: &mut ObjectStream, at: Option<Position>, command: u16, objdesc: ObjDesc) {
        let mut w = Writer::new();
        MovementBody {
            current_style: PEACE,
            interpreted: Some(InterpretedMotionState {
                current_style: Some(PEACE),
                forward_command: Some(command),
                ..InterpretedMotionState::default()
            }),
            ..MovementBody::default()
        }
        .write(&mut w)
        .expect("encodes");
        let mut physicsdesc = PhysicsDesc {
            bitfield: flags::SETUP | flags::MTABLE | flags::MOVEMENT,
            setup_id: Some(MAN.0),
            mtable_id: Some(MOTIONS),
            movement: Some((w.into_inner(), 0)),
            ..PhysicsDesc::default()
        };
        physicsdesc.timestamps.instance = 1;
        if let Some(at) = at {
            physicsdesc.bitfield |= flags::POSITION;
            physicsdesc.position = Some(PositionWire {
                objcell_id: at.cell.0,
                frame: dereth_protocol::types::Frame {
                    origin: at.frame.origin.into(),
                    orientation: at.frame.rotation.into(),
                },
            });
        }
        let payload = ObjectCreatePayload {
            id: BODY,
            objdesc,
            physicsdesc,
            ..ObjectCreatePayload::default()
        };
        apply(
            stream,
            Opcode::ITEM_CREATE_OBJECT,
            &ItemCreateObject(payload),
        );
    }

    /// The server giving it the look `objdesc`.
    fn dress(stream: &mut ObjectStream, objdesc: ObjDesc) {
        let m = ItemObjDescEvent {
            id: BODY,
            objdesc,
            timestamps: dereth_protocol::types::PhysicsEventStamp {
                instance: 1,
                event: 1,
            },
        };
        apply(stream, Opcode::ITEM_OBJ_DESC_EVENT, &m);
    }

    struct Scene {
        store: Arc<RetailDatStore>,
        cfg: SceneConfig,
        ws: WorldState,
        stream: ObjectStream,
        at: Position,
    }

    impl Scene {
        /// Holtburg with the player's body standing in it.
        fn new() -> Self {
            let store = Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
                panic!(
                    "the retail dats are this test's oracle and they are not under {}",
                    dereth_dat::testing::dat_dir().display()
                )
            }));
            let cfg = SceneConfig {
                landblock: 0xA9B4,
                character: true,
                ..SceneConfig::default()
            };
            let (ws, _) = crate::world_build::load(&store, &cfg).expect("the world loads");
            let at = ws.character.as_ref().expect("a body").position();
            Self {
                store,
                cfg,
                ws,
                stream: ObjectStream::new(),
                at,
            }
        }

        fn sync(&mut self) -> Vec<(ObjectId, ObjDesc)> {
            let mut drawn = Drawn::default();
            let mut counters = ObjectCounters::default();
            sync_objects(
                &mut self.ws,
                &self.store,
                &self.cfg,
                &mut self.stream,
                &mut counters,
                &mut drawn,
            )
            .expect("the objects are made");
            assert_eq!(counters.objdesc_failures, 0);
            drawn.0
        }

        fn driver(&self) -> Rc<RefCell<MotionDriver>> {
            Rc::clone(&self.ws.objects[&BODY].sim.driver)
        }

        /// The part and the pictures swapped on it, for each of the body's first three parts.
        fn look(&self) -> Vec<(u32, Vec<(u32, u32)>)> {
            look_of(&self.driver().borrow().part_array.parts)
        }
    }

    fn look_of(parts: &[dereth_animation::parts::PhysicsPart]) -> Vec<(u32, Vec<(u32, u32)>)> {
        parts[..3]
            .iter()
            .map(|p| {
                let maps = p.surface_overrides.as_ref().map(|s| {
                    s.texture_maps
                        .iter()
                        .map(|(old, new)| (old.0, new.0))
                        .collect()
                });
                (p.gfxobj_id.0, maps.unwrap_or_default())
            })
            .collect()
    }

    /// What a body is playing: every animation queued, and the frame it is on.
    fn playing(driver: &MotionDriver) -> (Vec<(u32, i32, i32)>, i32) {
        let nodes = driver.sequence.nodes().iter();
        (
            nodes
                .map(|n| (n.anim_id.0, n.low_frame, n.high_frame))
                .collect(),
            driver.sequence.curr_frame_number(),
        )
    }

    /// Behaviour: objects.appearance.a-new-look-leaves-the-body-doing-what-it-did
    /// A corpse given a look the moment after it is made goes on lying dead, and a man walking
    /// goes on from the frame he was on: the same body, where it was, wearing the new parts.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_new_look_leaves_a_body_doing_what_it_did() {
        let standing = {
            let mut s = Scene::new();
            create(&mut s.stream, Some(s.at), 0x03, ObjDesc::default());
            s.sync();
            let driver = s.driver();
            let p = playing(&driver.borrow());
            p
        };
        for command in [DEAD, WALKING] {
            let mut s = Scene::new();
            create(&mut s.stream, Some(s.at), command, ObjDesc::default());
            s.sync();
            let body = s.driver();
            body.borrow_mut()
                .sequence
                .update(0.4, None, &mut Vec::new());
            let before = playing(&body.borrow());
            assert_ne!(before.0, standing.0, "{command:#x}: it is not standing");
            if command == WALKING {
                assert_ne!(before.1, 0, "part way through a step");
            }
            let place = s.ws.objects[&BODY].sim.position;

            dress(&mut s.stream, swaps(&[(1, SLEEVE)]));
            let drawn = s.sync();
            assert_eq!(drawn, [(BODY, swaps(&[(1, SLEEVE)]))], "drawn once more");
            assert!(Rc::ptr_eq(&body, &s.driver()), "the same body");
            assert_eq!(playing(&body.borrow()), before, "{command:#x}");
            assert_eq!(s.ws.objects[&BODY].sim.position, place);
            assert_eq!(s.look()[1].0, SLEEVE);
        }
    }

    /// Behaviour: objects.appearance.a-new-look-changes-only-the-parts-it-names
    /// A garment put on and taken off: the look that takes it off names the body's own part, which
    /// also takes the garment's pictures off it. A part a look does not name keeps what it wore,
    /// and the look kept for the body, given to a new one, dresses it the same.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_new_look_changes_only_the_parts_it_names() {
        let [cloth, red, blue] = [0x0500_0001u32, 0x0500_0002, 0x0500_0003];
        let mut s = Scene::new();
        create(&mut s.stream, Some(s.at), DEAD, ObjDesc::default());
        s.sync();
        let bare = s.look();
        let on = pictures(
            swaps(&[(1, SLEEVE), (2, GLOVE)]),
            &[(1, cloth, red), (2, cloth, red)],
        );
        dress(&mut s.stream, on);
        s.sync();
        let dyed = vec![(cloth, red)];
        assert_eq!(
            s.look(),
            [
                bare[0].clone(),
                (SLEEVE, dyed.clone()),
                (GLOVE, dyed.clone())
            ]
        );
        // The sleeve comes off by naming the arm; the glove is not named, and is only dyed.
        let off = pictures(swaps(&[(1, bare[1].0)]), &[(2, cloth, blue)]);
        dress(&mut s.stream, off);
        let drawn = s.sync();
        let look = s.look();
        assert_eq!(
            look,
            [
                bare[0].clone(),
                bare[1].clone(),
                (GLOVE, vec![(cloth, blue)])
            ]
        );
        let assets = anim_assets(&mut s.ws, &s.store);
        let afresh = parts_of_create(&assets, MAN, &drawn[0].1).expect("a man");
        assert_eq!(look_of(&afresh), look, "what is drawn is what it wears");
    }

    /// Behaviour: none (an object the client has not built yet)
    /// A look given to an object that is nowhere, or in the same batch as its create, is the one
    /// it is built wearing, once.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn an_object_not_built_yet_is_built_wearing_its_newest_look() {
        let mut s = Scene::new();
        create(&mut s.stream, None, DEAD, ObjDesc::default());
        assert!(s.sync().is_empty(), "it is nowhere");
        dress(&mut s.stream, swaps(&[(1, SLEEVE)]));
        assert!(s.sync().is_empty(), "still nowhere");
        assert_eq!(
            s.stream.presence(BODY).expect("known").objdesc,
            swaps(&[(1, SLEEVE)])
        );

        let mut s = Scene::new();
        create(&mut s.stream, Some(s.at), DEAD, ObjDesc::default());
        dress(&mut s.stream, swaps(&[(1, SLEEVE)]));
        assert_eq!(s.sync(), [(BODY, swaps(&[(1, SLEEVE)]))]);
        assert_eq!(s.look()[1].0, SLEEVE);
        assert!(s.sync().is_empty(), "and not again");
    }
}

#[cfg(test)]
mod waiting_creates_tests {
    //! Behaviour: none (which waiting messages this client reads ahead, not a retail claim)
    use super::*;
    use dereth_primitives::{IncomingMessage, NetBlobId, NetQueue, RecipientId};
    use dereth_protocol::objects::{ItemCreateObject, ItemDeleteObject, ObjectCreatePayload};
    use dereth_protocol::types::physicsdesc::flags;

    fn message(blob: &[u8]) -> IncomingMessage {
        IncomingMessage {
            opcode: u32::from_le_bytes(blob[..4].try_into().expect("an opcode")),
            queue: NetQueue::WorldObjects,
            sender: RecipientId(0),
            blob_id: NetBlobId(0),
            body: blob[4..].to_vec(),
        }
    }

    /// `Item_CreateObject` for `id` of `setup`, standing somewhere, held, or neither.
    fn create(id: u32, setup: u32, placed: bool, held: bool) -> IncomingMessage {
        let mut p = ObjectCreatePayload {
            id: ObjectId(id),
            ..ObjectCreatePayload::default()
        };
        p.physicsdesc.bitfield |= flags::SETUP;
        p.physicsdesc.setup_id = Some(setup);
        if placed {
            p.physicsdesc.bitfield |= flags::POSITION;
            p.physicsdesc.position = Some(dereth_protocol::types::PositionWire::default());
        }
        if held {
            p.physicsdesc.bitfield |= flags::PARENT;
            p.physicsdesc.parent = Some((ObjectId(0x7000_0001), 1));
        }
        p.objdesc
            .texture_changes
            .push(dereth_protocol::types::TextureMapChange {
                part_index: 0,
                old_tex_id: 0x0500_0001,
                new_tex_id: 0x0500_0000 | (id & 0xFFFF),
            });
        message(&dereth_protocol::write_blob(&ItemCreateObject(p)).expect("encodes"))
    }

    /// **The creates read ahead are those that will stand in the world, in the order they wait:
    /// each with its setup and its own description, the player's own, an item in a container and
    /// every other message left out.**
    #[test]
    fn the_creates_read_ahead_are_the_objects_that_will_stand_in_the_world() {
        let player = 0x5000_0001;
        let messages = [
            create(0x7000_0001, 0x0200_0010, true, false),
            message(
                &dereth_protocol::write_blob(&ItemDeleteObject {
                    id: ObjectId(0x7000_0009),
                    instance_sequence: 1,
                })
                .expect("encodes"),
            ),
            create(player, 0x0200_0001, true, false),
            create(0x7000_0002, 0x0200_0020, false, false),
            create(0x7000_0003, 0x0200_0030, false, true),
        ];
        let creates = waiting_creates(messages.iter(), Some(ObjectId(player)));
        let got: Vec<_> = creates
            .iter()
            .map(|(s, d)| (s.0, d.texture_changes.first().map(|t| t.new_tex_id)))
            .collect();
        assert_eq!(
            got,
            vec![
                (0x0200_0010, Some(0x0500_0001)),
                (0x0200_0030, Some(0x0500_0003)),
            ]
        );
    }
}
