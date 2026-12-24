//! What a client is sent of a phantom and of what it holds: the messages it is sent of any other
//! player, written from what the phantom's clients have of it.

use dereth_network_protocol::phase::{
    Action, Effect, HeldItem, Look, Motion, PartChange, PhaseState as State, Sound as SoundPlayed,
    Subpalette, TextureChange, MAX_ACTIONS, READY,
};
use dereth_primitives::{ObjectId, Position as PPosition};
use dereth_protocol::movement::{position_flags, MovementPositionEvent, PositionPack};
use dereth_protocol::objects::{
    ItemCreateObject, ItemDeleteObject, ItemObjDescEvent, ItemParentEvent, ItemSetState,
    ObjectCreatePayload,
};
use dereth_protocol::types::physicsdesc::{flags as physics, ChildLink};
use dereth_protocol::types::weeniedesc::header;
use dereth_protocol::types::{
    AnimPartChange, ObjDesc, PhysicsDesc, PhysicsEventStamp, PhysicsTimestamps, PositionWire,
    PublicWeenieDesc, TextureMapChange,
};
use dereth_world_data::command_numbering::CommandNumbering;
use empyrean_entity::enums::{
    MotionCommand, MotionFlags, MotionStance, MovementParams, MovementType, ObjectDescriptionFlag,
    PhysicsState, RadarBehavior, Usable,
};
use empyrean_entity::ObjectGuid;
use empyrean_net::GameMessageGroup;

use super::keep_latest;
use super::motion::{WALK_ARRIVE, WALK_FAIL_SPARE};
use super::phantom::{HeldShown, Phantom};
use crate::network::game_messages::game_message::{
    ace_str, ushort_sequence, BinaryWriter, GameMessage,
};
use crate::network::game_messages::game_message_opcode::GameMessageOpcode;
use crate::network::motion::interpreted_motion_state::InterpretedMotionState;
use crate::network::motion::move_to_parameters::MoveToParameters;
use crate::network::motion::move_to_position::MoveToPosition;
use crate::network::motion::movement_data::{self, MovementData};
use crate::network::motion::movement_invalid::MovementInvalid;
use crate::network::sequence::sequence_manager::SequenceManager;
use crate::network::sequence::sequence_type::SequenceType;
use crate::network::structure::origin::Origin;
use crate::World;

/// What a phantom's public description names, as a player's: the class and icon of a character.
const PLAYER_CLASS: u32 = 1;
const PLAYER_ICON: u32 = 0x0600_1036;
/// `ITEM_TYPE` creature.
const CREATURE: u32 = 0x10;

/// What a phantom's public description names for an item it holds: a thing, of no class the player
/// sees, stuck and hidden from the interface (it shows in no list, and a click on it passes to the
/// world).
const HELD_CLASS: u32 = 1;
const HELD_ICON: u32 = 0x0600_1036;
/// `ITEM_TYPE` misc.
const HELD_TYPE: u32 = 0x80;

/// What this world writes every phantom with: its files' command numbering, and the operator's
/// translucency and radar color.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pen {
    numbering: CommandNumbering,
    translucency: f32,
    radar_color: u8,
}

impl Pen {
    pub fn of(w: &World) -> Self {
        let s = &w.federation.settings.phasing;
        Self {
            numbering: w.dats.portal_dat().command_numbering(),
            translucency: s.translucency,
            radar_color: s.radar_color,
        }
    }
}

// ---- motion --------------------------------------------------------------------------------------

/// A state's motion as a movement: its stance and its commands, and the one-shot motions it began.
fn movement(state: &State, guid: ObjectGuid) -> MovementData {
    let m = &state.motion;
    #[allow(clippy::cast_possible_truncation)] // within the speed bounds
    let speed = |s: Option<f64>| s.unwrap_or(1.0) as f32;
    let mut s = InterpretedMotionState {
        current_style: MotionStance(m.stance),
        forward_command: MotionCommand(m.forward.unwrap_or(READY)),
        forward_speed: speed(m.forward_speed),
        sidestep_command: MotionCommand(m.side.unwrap_or(0)),
        sidestep_speed: speed(m.side_speed),
        turn_command: MotionCommand(m.turn.unwrap_or(0)),
        turn_speed: speed(m.turn_speed),
        ..InterpretedMotionState::new()
    };
    for a in &state.actions {
        s.add_command(guid, MotionCommand(a.command), speed(a.speed));
    }
    s.flags = s.build_movement_flags();
    // The server's own motion, as for any object it moves.
    MovementData {
        world_object: guid,
        is_autonomous: false,
        movement_type: MovementType::Invalid,
        motion_flags: MotionFlags::default(),
        current_style: MotionStance(m.stance),
        invalid: Some(MovementInvalid::from_state(s)),
        ..MovementData::default()
    }
}

/// `Movement_SetObjectMovement` (`0xF74C`) of `data`, in `numbering`.
fn movement_message(
    guid: ObjectGuid,
    data: &MovementData,
    seq: &mut SequenceManager,
    numbering: CommandNumbering,
) -> GameMessage {
    let mut msg = GameMessage::with_capacity(
        GameMessageOpcode::Motion,
        GameMessageGroup::SmartboxQueue,
        88,
    );
    msg.data.write_guid(guid);
    msg.data
        .write_bytes(&seq.get_current_sequence(SequenceType::ObjectInstance));
    movement_data::write(&mut msg.data, data, true, seq, numbering);
    msg
}

/// The movement bytes of a state's motion, as a create carries them (no header), in `numbering`.
#[must_use]
fn movement_bytes(
    state: &State,
    id: u32,
    seq: &mut SequenceManager,
    numbering: CommandNumbering,
) -> Vec<u8> {
    let data = movement(state, ObjectGuid::new(id));
    let mut out = Vec::new();
    movement_data::write(&mut out, &data, false, seq, numbering);
    out
}

/// `Movement_SetObjectMovement` (`0xF74C`) of a state's motion, with the one-shot motions it began,
/// in `numbering`.
fn motion_bytes(
    state: &State,
    id: u32,
    seq: &mut SequenceManager,
    numbering: CommandNumbering,
) -> GameMessage {
    let guid = ObjectGuid::new(id);
    movement_message(guid, &movement(state, guid), seq, numbering)
}

/// `Movement_SetObjectMovement` (`0xF74C`) of a phantom's motion, in this world's own command
/// numbering, with the one-shot motions `began`, those held back in the air before them.
pub(super) fn motion(p: &mut Phantom, pen: &Pen, began: &[Action]) -> Option<GameMessage> {
    let id = p.body.id?;
    let mut state = p.state.clone()?;
    state.actions = p.body.owed.take().unwrap_or_default();
    state.actions.extend_from_slice(began);
    keep_latest(&mut state.actions, MAX_ACTIONS);
    if let Some(shown) = &p.body.shown {
        state = shown.playing(&state);
    }
    Some(motion_bytes(&state, id.0, &mut p.body.seq, pen.numbering))
}

/// `Movement_SetObjectMovement` (`0xF74C`) of a phantom leaving the ground: its stance, and
/// standing, nothing else, so that the client keeps the velocity that follows.
pub(super) fn takeoff(p: &mut Phantom, pen: &Pen) -> Option<GameMessage> {
    let mut state = p.playing()?;
    state.motion = Motion {
        stance: state.motion.stance,
        ..Motion::standing()
    };
    let id = p.body.id?;
    Some(motion_bytes(&state, id.0, &mut p.body.seq, pen.numbering))
}

/// `Movement_SetObjectMovement` (`0xF74C`) walking a phantom to `at`, `gap` meters across, or
/// running it there at `run_rate`: arriving within [`WALK_ARRIVE`] of the spot, measured from its
/// place rather than from the edge of its body (a spot on the ground lies below its place, which
/// stands a little above it), then turning to face `heading`; giving up past [`WALK_FAIL_SPARE`]
/// beyond the gap.
pub(super) fn walk(
    p: &mut Phantom,
    pen: &Pen,
    at: &PPosition,
    run_rate: Option<f32>,
    heading: f64,
    gap: f64,
) -> Option<GameMessage> {
    let stance = p.playing()?.motion.stance;
    let guid = ObjectGuid::new(p.body.id?.0);
    let gait = if run_rate.is_some() {
        MovementParams::CanRun
    } else {
        MovementParams::CanWalk
    };
    let flags = MovementParams::StopCompletely.0
        | MovementParams::CancelMoveTo.0
        | MovementParams::ModifyInterpretedState.0
        | MovementParams::ModifyRawState.0
        | MovementParams::SetHoldKey.0
        | MovementParams::MoveTowards.0
        | MovementParams::UseFinalHeading.0
        | MovementParams::CanWalkBackwards.0
        | MovementParams::CanSideStep.0
        | gait.0;
    #[allow(clippy::cast_possible_truncation)] // a heading, below 360; a walk's few meters
    let params = MoveToParameters {
        movement_parameters: MovementParams(flags),
        distance_to_object: WALK_ARRIVE as f32,
        min_distance: 0.0,
        fail_distance: (gap + WALK_FAIL_SPARE) as f32,
        speed: 1.0,
        walk_run_threshold: 15.0,
        desired_heading: heading as f32,
    };
    let o = at.frame.origin;
    let data = MovementData {
        world_object: guid,
        is_autonomous: false,
        movement_type: MovementType::MoveToPosition,
        motion_flags: MotionFlags::default(),
        current_style: MotionStance(stance),
        move_to_position: Some(MoveToPosition {
            origin: Origin::new(at.cell.0, empyrean_entity::Vector3::new(o.x, o.y, o.z)),
            move_to_params: params,
            run_rate: run_rate.or(p.run_rate).unwrap_or(1.0),
        }),
        ..MovementData::default()
    };
    Some(movement_message(
        guid,
        &data,
        &mut p.body.seq,
        pen.numbering,
    ))
}

// ---- places --------------------------------------------------------------------------------------

fn wire_position(at: &PPosition) -> PositionWire {
    let (o, r) = (at.frame.origin, at.frame.rotation);
    PositionWire {
        objcell_id: at.cell.0,
        frame: dereth_protocol::types::Frame {
            origin: dereth_protocol::types::Vec3 {
                x: o.x,
                y: o.y,
                z: o.z,
            },
            orientation: dereth_protocol::types::Quat {
                w: r.w,
                x: r.x,
                y: r.y,
                z: r.z,
            },
        },
    }
}

/// `Movement_PositionEvent` (`0xF748`) of a phantom standing at `at`, on the ground (the client
/// moves another object only to a place it stands on); with a new arrival's stamp when `arrives`,
/// which puts it there at once.
pub(super) fn position(p: &mut Phantom, at: &PPosition, arrives: bool) -> Option<GameMessage> {
    let id = p.body.id?;
    let r = at.frame.rotation;
    let mut flags = position_flags::IS_GROUNDED;
    for (component, absent) in [
        (r.w, position_flags::ORIENTATION_HAS_NO_W),
        (r.x, position_flags::ORIENTATION_HAS_NO_X),
        (r.y, position_flags::ORIENTATION_HAS_NO_Y),
        (r.z, position_flags::ORIENTATION_HAS_NO_Z),
    ] {
        if component == 0.0 {
            flags |= absent;
        }
    }
    let wire = wire_position(at);
    let s = &mut p.body.seq;
    let position = PositionPack {
        flags,
        origin: dereth_protocol::types::Origin {
            objcell_id: wire.objcell_id,
            origin: wire.frame.origin,
        },
        orientation: wire.frame.orientation,
        velocity: None,
        placement_id: None,
        instance_timestamp: current(s, SequenceType::ObjectInstance),
        position_timestamp: next(s, SequenceType::ObjectPosition),
        teleport_timestamp: if arrives {
            next(s, SequenceType::ObjectTeleport)
        } else {
            current(s, SequenceType::ObjectTeleport)
        },
        force_position_timestamp: current(s, SequenceType::ObjectForcePosition),
    };
    Some(GameMessage::from_proto(
        GameMessageOpcode::UpdatePosition,
        GameMessageGroup::SmartboxQueue,
        &MovementPositionEvent { id, position },
    ))
}

/// `Movement_VectorUpdate` (`0xF74E`) of a phantom moving at `velocity` (east, north and up, meters
/// a second), not turning.
pub(super) fn vector(p: &mut Phantom, velocity: [f64; 3]) -> Option<GameMessage> {
    let id = p.body.id?;
    let mut msg = GameMessage::with_capacity(
        GameMessageOpcode::VectorUpdate,
        GameMessageGroup::SmartboxQueue,
        36,
    );
    msg.data.write_guid(ObjectGuid::new(id.0));
    for v in velocity {
        #[allow(clippy::cast_possible_truncation)] // within the jump's bounds
        msg.data.write_f32(v as f32);
    }
    for _ in 0..3 {
        msg.data.write_f32(0.0);
    }
    let s = &mut p.body.seq;
    msg.data
        .write_bytes(&s.get_current_sequence(SequenceType::ObjectInstance));
    msg.data
        .write_bytes(&s.get_next_sequence(SequenceType::ObjectVector));
    Some(msg)
}

// ---- the phantom itself --------------------------------------------------------------------------

fn current(s: &mut SequenceManager, of: SequenceType) -> u16 {
    ushort_sequence(&s.get_current_sequence(of))
}

fn next(s: &mut SequenceManager, of: SequenceType) -> u16 {
    ushort_sequence(&s.get_next_sequence(of))
}

/// An object's stamps as its description gives them.
fn stamps(s: &mut SequenceManager) -> PhysicsTimestamps {
    PhysicsTimestamps {
        position: current(s, SequenceType::ObjectPosition),
        movement: current(s, SequenceType::ObjectMovement),
        state: current(s, SequenceType::ObjectState),
        vector: current(s, SequenceType::ObjectVector),
        teleport: current(s, SequenceType::ObjectTeleport),
        server_controlled_move: current(s, SequenceType::ObjectServerControl),
        force_position: current(s, SequenceType::ObjectForcePosition),
        objdesc: current(s, SequenceType::ObjectVisualDesc),
        instance: current(s, SequenceType::ObjectInstance),
    }
}

/// The physics state of everything of a phantom: ethereal and ignoring collisions, so that nothing
/// meets it (the ground, buildings and fixed objects still hold it up and stop it), and lit.
fn untouchable() -> PhysicsState {
    PhysicsState::Ethereal | PhysicsState::IgnoreCollisions | PhysicsState::LightingOn
}

/// A phantom's own physics state: [`untouchable`], and held at an edge deeper than a step, along
/// which its motion slides it, as any player is; and falling where nothing holds it up, as any
/// player does, when it `falls`: not on ground too steep to walk, where it stands where it is put.
fn physics_state(falls: bool) -> PhysicsState {
    let s = untouchable() | PhysicsState::EdgeSlide;
    if falls {
        s | PhysicsState::Gravity
    } else {
        s
    }
}

/// What brings a phantom to a client, standing at `at`: its create, and what it holds.
///
/// The client sets up each object it creates as a body that falls and has not yet met the ground,
/// plays the create's motion on it as such a body plays any motion (falling), and only then takes
/// the create's physics state; a body that falls plays its motion again on meeting the ground, and
/// one that does not never does, so it would go on falling in place until its next motion. So one
/// that falls, as any player does, needs nothing more: it meets the ground where it is put. After
/// one that does not (it stands on ground too steep to walk) comes its motion.
pub(super) fn creates(p: &mut Phantom, pen: &Pen, at: &PPosition) -> Vec<GameMessage> {
    let Some(create) = create(p, pen, at) else {
        return Vec::new();
    };
    let mut msgs = vec![create];
    let locations: Vec<u32> = p.body.held.keys().copied().collect();
    msgs.extend(
        locations
            .into_iter()
            .filter_map(|l| held_create(p, pen, l, at)),
    );
    if !p.body.falls {
        msgs.extend(motion(p, pen, &[]));
    }
    msgs
}

/// `Item_CreateObject` (`0xF745`) of a phantom standing at `at`: a player's create, under its
/// stand-in id and its address, not attackable nor usable and never a player-killer, always on the
/// radar in the operator's color, untouchable ([`physics_state`]), with the operator's translucency.
fn create(p: &mut Phantom, pen: &Pen, at: &PPosition) -> Option<GameMessage> {
    let falls = p.body.falls;
    let state = p.playing()?;
    let id = p.body.id?;
    let look = &p.body.shown.as_ref()?.look;
    let s = &mut p.body.seq;
    let movement = movement_bytes(&state, id.0, s, pen.numbering);
    let mut bitfield = physics::MOVEMENT | physics::POSITION | physics::MTABLE | physics::SETUP;
    let translucent = pen.translucency > 0.0;
    // What it holds, created after it.
    let children: Vec<ChildLink> = p
        .body
        .held
        .iter()
        .map(|(&location, h)| ChildLink {
            child_id: h.id,
            location_id: location,
        })
        .collect();
    for (there, flag) in [
        (look.sound_table.is_some(), physics::STABLE),
        (look.effect_table.is_some(), physics::PETABLE),
        (look.scale.is_some(), physics::OBJSCALE),
        (translucent, physics::TRANSLUCENCY),
        (!children.is_empty(), physics::CHILDREN),
    ] {
        if there {
            bitfield |= flag;
        }
    }
    #[allow(clippy::cast_possible_truncation)] // within the scale bounds
    let physicsdesc = PhysicsDesc {
        bitfield,
        state: physics_state(falls).0.cast_unsigned(),
        movement: Some((movement, 0)),
        position: Some(wire_position(at)),
        mtable_id: Some(look.motion_table),
        stable_id: look.sound_table,
        phstable_id: look.effect_table,
        setup_id: Some(look.setup),
        object_scale: look.scale.map(|s| s as f32),
        translucency: translucent.then_some(pen.translucency),
        children: (!children.is_empty()).then_some(children),
        timestamps: stamps(s),
        ..PhysicsDesc::default()
    };
    let wdesc = PublicWeenieDesc {
        header: header::USEABILITY | header::BLIP_COLOR | header::RADAR_ENUM,
        name: ace_str(p.who.to_string().as_str()),
        wcid: PLAYER_CLASS,
        icon_id: PLAYER_ICON,
        obj_type: CREATURE,
        // A player, which cannot be picked up, and is not attackable: the client offers no attack
        // on it.
        bitfield: (ObjectDescriptionFlag::Player.0 | ObjectDescriptionFlag::Stuck.0)
            .cast_unsigned(),
        useability: Some(Usable::No.0),
        blip_color: Some(pen.radar_color),
        radar_enum: Some(RadarBehavior::ShowAlways.0),
        ..PublicWeenieDesc::default()
    };
    Some(GameMessage::from_proto(
        GameMessageOpcode::ObjectCreate,
        GameMessageGroup::SmartboxQueue,
        &ItemCreateObject(ObjectCreatePayload {
            id,
            objdesc: look_desc(look),
            physicsdesc,
            wdesc,
        }),
    ))
}

/// An object description of a palette and its changes, its textures' and its parts': the palette
/// only with ranges of it replaced.
fn desc_of(
    palette: Option<u32>,
    subpalettes: &[Subpalette],
    textures: &[TextureChange],
    parts: &[PartChange],
) -> ObjDesc {
    ObjDesc {
        palette_id: if subpalettes.is_empty() {
            0
        } else {
            palette.unwrap_or(0)
        },
        subpalettes: subpalettes
            .iter()
            .map(|s| dereth_protocol::types::Subpalette {
                sub_id: s.id,
                offset: s.offset,
                num_colors: s.length,
            })
            .collect(),
        texture_changes: textures
            .iter()
            .map(|t| TextureMapChange {
                part_index: t.part,
                old_tex_id: t.old,
                new_tex_id: t.new,
            })
            .collect(),
        anim_part_changes: parts
            .iter()
            .map(|p| AnimPartChange {
                part_index: p.part,
                part_id: p.id,
            })
            .collect(),
    }
}

fn look_desc(look: &Look) -> ObjDesc {
    desc_of(look.palette, &look.subpalettes, &look.textures, &look.parts)
}

/// `Item_SetState` (`0xF74B`) of a phantom: its physics state, as it falls now.
pub(super) fn set_state(p: &mut Phantom) -> Option<GameMessage> {
    let id = p.body.id?;
    let s = &mut p.body.seq;
    let timestamps = PhysicsEventStamp {
        instance: current(s, SequenceType::ObjectInstance),
        event: next(s, SequenceType::ObjectState),
    };
    Some(GameMessage::from_proto(
        GameMessageOpcode::SetState,
        GameMessageGroup::SmartboxQueue,
        &ItemSetState {
            state: physics_state(p.body.falls).0.cast_unsigned(),
            id,
            timestamps,
        },
    ))
}

/// `Item_ObjDescEvent` (`0xF625`) of an object's look.
fn desc_event(id: ObjectId, objdesc: ObjDesc, s: &mut SequenceManager) -> GameMessage {
    let timestamps = PhysicsEventStamp {
        instance: current(s, SequenceType::ObjectInstance),
        event: next(s, SequenceType::ObjectVisualDesc),
    };
    GameMessage::from_proto(
        GameMessageOpcode::ObjDescEvent,
        GameMessageGroup::SmartboxQueue,
        &ItemObjDescEvent {
            id,
            objdesc,
            timestamps,
        },
    )
}

/// `Item_ObjDescEvent` (`0xF625`) of a phantom's look.
pub(super) fn obj_desc(p: &mut Phantom) -> Option<GameMessage> {
    let objdesc = look_desc(&p.body.shown.as_ref()?.look);
    Some(desc_event(p.body.id?, objdesc, &mut p.body.seq))
}

/// `Item_DeleteObject` (`0xF747`) of an object.
fn delete(id: ObjectId, s: &mut SequenceManager) -> GameMessage {
    GameMessage::from_proto(
        GameMessageOpcode::ObjectDelete,
        GameMessageGroup::SmartboxQueue,
        &ItemDeleteObject {
            id,
            instance_sequence: current(s, SequenceType::ObjectInstance),
        },
    )
}

/// What takes a phantom from a client: `Item_DeleteObject` (`0xF747`) of each item it holds, then of
/// itself.
pub(super) fn deletes(p: &mut Phantom) -> Vec<GameMessage> {
    let Some(id) = p.body.id else {
        return Vec::new();
    };
    let mut msgs: Vec<GameMessage> = p.body.held.values_mut().map(held_delete).collect();
    msgs.push(delete(id, &mut p.body.seq));
    msgs
}

/// `Effects_PlayScriptType` (`0xF755`) of each effect and `Effects_SoundEvent` (`0xF750`) of each
/// sound, in order, on a phantom: the client plays each through the phantom's own table.
pub(super) fn played(p: &Phantom, effects: &[Effect], sounds: &[SoundPlayed]) -> Vec<GameMessage> {
    use crate::network::game_messages::messages::game_message_script::game_message_script;
    use crate::network::game_messages::messages::game_message_sound::game_message_sound;
    use empyrean_entity::enums::{PlayScript, Sound};
    let Some(id) = p.body.id else {
        return Vec::new();
    };
    let guid = ObjectGuid::new(id.0);
    #[allow(clippy::cast_possible_truncation)] // within the intensity bounds
    let power = |v: Option<f64>| v.unwrap_or(1.0) as f32;
    effects
        .iter()
        .map(|e| game_message_script(guid, PlayScript(e.script), power(e.intensity)))
        .chain(
            sounds
                .iter()
                .map(|s| game_message_sound(guid, Sound(s.sound), power(s.volume))),
        )
        .collect()
}

// ---- what it holds -------------------------------------------------------------------------------

/// `Item_CreateObject` (`0xF745`) of what a phantom holds at `location`, at the phantom's place
/// `at`: an object of its own, parented to the phantom at that holding place in its placement
/// frame, with its look and scale, as translucent as the more of its own and the operator's,
/// ethereal and ignoring collisions and never falling, and hidden from the interface.
pub(super) fn held_create(
    p: &mut Phantom,
    pen: &Pen,
    location: u32,
    at: &PPosition,
) -> Option<GameMessage> {
    let parent = p.body.id?;
    let h = p.body.held.get_mut(&location)?;
    let item = &h.item;
    #[allow(clippy::cast_possible_truncation)] // within the translucency bounds
    let translucency = item
        .translucency
        .map_or(0.0, |t| t as f32)
        .max(pen.translucency);
    let mut bitfield = physics::ANIMFRAME | physics::POSITION | physics::SETUP | physics::PARENT;
    if item.scale.is_some() {
        bitfield |= physics::OBJSCALE;
    }
    if translucency > 0.0 {
        bitfield |= physics::TRANSLUCENCY;
    }
    #[allow(clippy::cast_possible_truncation)] // within the scale bounds
    let physicsdesc = PhysicsDesc {
        bitfield,
        state: untouchable().0.cast_unsigned(),
        animframe_id: Some(item.placement),
        position: Some(wire_position(at)),
        setup_id: Some(item.setup),
        parent: Some((parent, location)),
        object_scale: item.scale.map(|s| s as f32),
        translucency: (translucency > 0.0).then_some(translucency),
        timestamps: stamps(&mut h.seq),
        ..PhysicsDesc::default()
    };
    let wdesc = PublicWeenieDesc {
        name: ace_str(item.name.as_str()),
        wcid: HELD_CLASS,
        icon_id: HELD_ICON,
        obj_type: HELD_TYPE,
        bitfield: (ObjectDescriptionFlag::Stuck.0 | ObjectDescriptionFlag::UiHidden.0)
            .cast_unsigned(),
        ..PublicWeenieDesc::default()
    };
    Some(GameMessage::from_proto(
        GameMessageOpcode::ObjectCreate,
        GameMessageGroup::SmartboxQueue,
        &ItemCreateObject(ObjectCreatePayload {
            id: h.id,
            objdesc: held_desc(item),
            physicsdesc,
            wdesc,
        }),
    ))
}

/// A held item's object description, as a look's.
fn held_desc(item: &HeldItem) -> ObjDesc {
    desc_of(item.palette, &item.subpalettes, &item.textures, &item.parts)
}

/// `Item_DeleteObject` (`0xF747`) of a held item.
pub(super) fn held_delete(h: &mut HeldShown) -> GameMessage {
    delete(h.id, &mut h.seq)
}

/// `Item_ParentEvent` (`0xF749`) of what a phantom holds at `location`: held there, in its
/// placement frame.
pub(super) fn held_parent(p: &mut Phantom, location: u32) -> Option<GameMessage> {
    let creature = p.body.id?;
    let instance = current(&mut p.body.seq, SequenceType::ObjectInstance);
    let h = p.body.held.get_mut(&location)?;
    let event = next(&mut h.seq, SequenceType::ObjectPosition);
    Some(GameMessage::from_proto(
        GameMessageOpcode::ParentEvent,
        GameMessageGroup::SmartboxQueue,
        &ItemParentEvent {
            creature,
            item: h.id,
            location,
            placement_frame: h.item.placement,
            timestamps: PhysicsEventStamp { instance, event },
        },
    ))
}

/// `Item_ObjDescEvent` (`0xF625`) of what a phantom holds at `location`.
pub(super) fn held_obj_desc(p: &mut Phantom, location: u32) -> Option<GameMessage> {
    let h = p.body.held.get_mut(&location)?;
    let objdesc = held_desc(&h.item);
    Some(desc_event(h.id, objdesc, &mut h.seq))
}

#[cfg(test)]
mod tests {
    use dereth_network_protocol::Address;

    use super::*;

    fn u16_at(b: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([b[at], b[at + 1]])
    }

    /// Divergence: V-phasing
    ///
    /// A phantom's motion carries the final client's command numbers on the link and goes to the
    /// client in this world's own numbering, as a player's does: a world on older files sends its
    /// stance and its one-shot motions as its own indices.
    #[test]
    fn a_phantoms_motion_goes_out_in_this_worlds_own_numbering() {
        let s = State {
            who: Address::parse("Ann@frost").expect("an address"),
            cell: 0xA9B4_0019,
            x: 84.25,
            y: 12.5,
            z: 94.0,
            heading: 270.0,
            motion: Motion {
                stance: MotionStance::AtlatlCombat.0,
                forward: Some(MotionCommand::RunForward.0),
                forward_speed: Some(2.9),
                ..Motion::standing()
            },
            grounded: true,
            actions: vec![Action {
                command: MotionCommand::LogOut.0,
                speed: None,
            }],
            effects: Vec::new(),
            sounds: Vec::new(),
            jump: None,
            age: 0.0,
        };
        let bytes =
            |numbering| movement_bytes(&s, 0x6000_0001, &mut SequenceManager::new(), numbering);
        let now = bytes(CommandNumbering::Final);
        let then = bytes(CommandNumbering::Before2015);
        assert_eq!(u16_at(&now, 2), 0x13B, "the final AtlatlCombat");
        assert_eq!(u16_at(&then, 2), 0x138, "the older AtlatlCombat");
        let m = motion_bytes(
            &s,
            0x6000_0001,
            &mut SequenceManager::new(),
            CommandNumbering::Before2015,
        );
        let body = dereth_protocol::read_body_padded::<
            dereth_protocol::movement::MovementSetObjectMovement,
        >(&m.data[4..])
        .expect("the motion decodes");
        assert_eq!(body.id, ObjectId(0x6000_0001));
        let b = body.decoded_movement().expect("its movement decodes");
        let st = b.body.interpreted.expect("an interpreted state");
        assert_eq!(st.current_style, Some(0x138));
        assert_eq!(st.actions.len(), 1, "the logout it began");
        assert_eq!(st.actions[0].command_index, 0x11B, "the older LogOut");
    }
}
