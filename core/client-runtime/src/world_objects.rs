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
        // The description's sound table overrides the setup's default, as its script table does
        // below; a zero names none.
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
        // The description's script table overrides the setup's; a zero names none, which is not
        // the same as the field being absent.
        if let Some(t) = p.phs_table {
            driver.script_table = (t != DataId(0)).then_some(t);
        }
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
    // and would otherwise stamp over the server's.
    if let (Some(t), Some(c)) = (p.phs_table, ws.character.as_ref()) {
        c.driver_mut().script_table = Some(t);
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
