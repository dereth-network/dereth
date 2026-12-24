//! A character of this world as the phase messages carry it: the motion the world shows of it, its
//! look, what its world shares of it, and what it holds.

use dereth_network_protocol::phase::{
    kind, Details, Face, Held, HeldItem, Look, Motion, PartChange, Subpalette, TextureChange,
    HELD_LOCATIONS, MAX_HELD, MAX_HELD_NAME_CHARS, MAX_HELD_PARTS, MAX_HELD_SUBPALETTES,
    MAX_HELD_TEXTURES, MAX_INTENSITY, MAX_PARTS, MAX_PLACEMENT, MAX_SPEED, MAX_SUBPALETTES,
    MAX_TEXTURES, READY, SCALE,
};
use dereth_network_protocol::Address;
use empyrean_entity::enums::{CommandMask, MotionCommand, MotionStance};
use empyrean_entity::{ObjDesc, ObjectGuid};

use crate::network::game_messages::game_message::known_type_did;
use crate::network::motion::interpreted_motion_state::InterpretedMotionState;
use crate::World;

/// Whether a motion command is an action (a one-shot motion: an emote, a swing, a cast's windup),
/// not a state the body holds (moving, standing, a gesture held for its length).
fn is_action(command: MotionCommand) -> bool {
    command.0 & CommandMask::Action.0 != 0 && command.0 & CommandMask::SubState.0 == 0
}

/// A motion the world shows, in `stance`, as the phase messages carry it, with the one-shot motions
/// it begins: a forward command that is an action, and those it lists.
pub(super) fn motion_of(
    stance: MotionStance,
    s: &InterpretedMotionState,
) -> (Motion, Vec<(MotionCommand, f32)>) {
    let command = |c: MotionCommand| (c != MotionCommand::Invalid).then_some(c.0);
    let speed = |s: f32| {
        let s = f64::from(s);
        #[allow(clippy::float_cmp)] // a speed of exactly 1 is left out, as the wire leaves it out
        (s.is_finite() && s != 1.0).then(|| s.clamp(-MAX_SPEED, MAX_SPEED))
    };
    let mut began = Vec::new();
    let forward = if is_action(s.forward_command) {
        began.push((s.forward_command, s.forward_speed));
        None
    } else {
        command(s.forward_command).filter(|&c| c != READY)
    };
    began.extend(
        s.commands
            .iter()
            .flatten()
            .filter(|c| c.motion_command != MotionCommand::Invalid)
            .map(|c| (c.motion_command, c.speed)),
    );
    let motion = Motion {
        stance: if stance.0 == 0 {
            MotionStance::NonCombat.0
        } else {
            stance.0
        },
        forward,
        forward_speed: forward.and_then(|_| speed(s.forward_speed)),
        side: command(s.sidestep_command),
        side_speed: command(s.sidestep_command).and_then(|_| speed(s.sidestep_speed)),
        turn: command(s.turn_command),
        turn_speed: command(s.turn_command).and_then(|_| speed(s.turn_speed)),
    };
    (motion, began)
}

/// An intensity or a volume as a state carries it: left out at 1, else within the bounds.
pub(super) fn strength(v: f32) -> Option<f64> {
    let v = f64::from(v);
    (v.is_finite() && (v - 1.0).abs() > f64::EPSILON)
        .then(|| v.clamp(-MAX_INTENSITY, MAX_INTENSITY))
}

/// An id of `base`'s kind as the object description names it, as the wire sends it; none when it
/// is no id of that kind.
fn id_of(value: u32, base: u32, player: ObjectGuid, field: &str) -> Option<u32> {
    let id = known_type_did(value, base, player, field);
    kind::is(id, base >> 24).then_some(id)
}

/// What an object's description changes of its model: its palette and the ranges of it replaced,
/// its textures and its parts.
struct Changes {
    palette: Option<u32>,
    subpalettes: Vec<Subpalette>,
    textures: Vec<TextureChange>,
    parts: Vec<PartChange>,
}

/// What `desc` changes of the model of `object`, no more of each than `most` (ranges, textures and
/// parts); an id of another kind than its place names is left out.
#[allow(clippy::cast_possible_truncation)] // the wire's bytes, as the object description writes them
fn changes_of(desc: &ObjDesc, object: ObjectGuid, most: (usize, usize, usize)) -> Changes {
    let palette = |id: u32, field: &str| id_of(id, 0x0400_0000, object, field);
    let texture = |id: u32, field: &str| id_of(id, 0x0500_0000, object, field);
    Changes {
        palette: palette(desc.palette_id, "palette"),
        subpalettes: desc
            .sub_palettes
            .iter()
            .filter_map(|p| {
                Some(Subpalette {
                    id: palette(p.sub_palette_id, "sub-palette")?,
                    offset: p.offset as u8,
                    length: p.length as u8,
                })
            })
            .take(most.0)
            .collect(),
        textures: desc
            .texture_changes
            .iter()
            .filter_map(|t| {
                Some(TextureChange {
                    part: t.part_index,
                    old: texture(t.old_texture, "old texture")?,
                    new: texture(t.new_texture, "new texture")?,
                })
            })
            .take(most.1)
            .collect(),
        parts: desc
            .anim_part_changes
            .iter()
            .filter_map(|a| {
                Some(PartChange {
                    part: a.index,
                    id: id_of(a.animation_id, 0x0100_0000, object, "part")?,
                })
            })
            .take(most.2)
            .collect(),
    }
}

/// An object's scale as the phase messages carry it: left out for its own size.
fn scale_of(scale: Option<f32>) -> Option<f64> {
    scale
        .map(f64::from)
        .filter(|s| s.is_finite() && (s - 1.0).abs() > 1e-6)
        .map(|s| s.clamp(SCALE.0, SCALE.1))
}

/// A local character's look as the phase messages carry it; none when it has no setup or motion
/// table to be drawn with.
pub(super) fn look_of(w: &mut World, who: &Address, player: ObjectGuid) -> Option<Look> {
    let o = w.objects.get(player)?;
    let (setup, motion_table) = (o.setup_table_id(), o.motion_table_id());
    let (sound, effect) = (o.sound_table_id(), o.physics_table_id());
    let scale = scale_of(o.obj_scale());
    if !kind::is(setup, kind::SETUP) || !kind::is(motion_table, kind::MOTION_TABLE) {
        return None;
    }
    let desc = crate::dispatch::calculate_obj_desc::calculate_obj_desc(w, player);
    let changes = changes_of(&desc, player, (MAX_SUBPALETTES, MAX_TEXTURES, MAX_PARTS));
    Some(Look {
        who: who.clone(),
        setup,
        motion_table,
        sound_table: kind::is(sound, kind::SOUND_TABLE).then_some(sound),
        effect_table: kind::is(effect, kind::EFFECT_TABLE).then_some(effect),
        palette: changes.palette,
        subpalettes: changes.subpalettes,
        textures: changes.textures,
        parts: changes.parts,
        scale,
    })
}

/// What the world shares of a local character, for a player who examines its phantom: its level,
/// heritage, gender and title, each within its bounds, as the directory shows them, and its face
/// when it has all six of its textures and palettes; none when it shares nothing.
pub(super) fn details_of(w: &World, who: &Address, player: ObjectGuid) -> Option<Details> {
    use dereth_network_protocol::directory as dir;
    use empyrean_entity::enums::{CharacterTitle, PropertyInt};
    let o = w.objects.get(player)?;
    let int = |p| o.get_property(p).and_then(|n: i32| u32::try_from(n).ok());
    let details = Details {
        who: who.clone(),
        level: int(PropertyInt::Level).filter(|l| (1..=100_000).contains(l)),
        heritage: int(PropertyInt::HeritageGroup)
            .and_then(|h| u8::try_from(h).ok())
            .filter(|h| (1..=13).contains(h)),
        gender: int(PropertyInt::Gender)
            .and_then(|g| u8::try_from(g).ok())
            .filter(|g| (1..=2).contains(g)),
        title: int(PropertyInt::CharacterTitleId)
            .filter(|&id| id > 0)
            .and_then(|id| crate::world_objects::player_character::get_title(w, CharacterTitle(id)))
            .filter(|t| dir::is_shown_text(t, dir::MAX_TITLE_CHARS)),
        face: face_of(o, player),
    };
    (details.level.is_some()
        || details.heritage.is_some()
        || details.gender.is_some()
        || details.title.is_some()
        || details.face.is_some())
    .then_some(details)
}

/// A local character's face as the phase messages carry it: the textures of its eyes, nose and
/// mouth and the palettes of its eyes, hair and skin; none unless it has all six, each of its kind.
fn face_of(
    o: &crate::world_objects::world_object::WorldObject,
    player: ObjectGuid,
) -> Option<Face> {
    use empyrean_entity::enums::PropertyDataId as D;
    let did = |p: D, base: u32| {
        o.get_property(p)
            .and_then(|v: u32| id_of(v, base, player, "face"))
    };
    let (texture, palette) = (0x0500_0000, 0x0400_0000);
    Some(Face {
        eyes_texture: did(D::EyesTexture, texture)?,
        nose_texture: did(D::NoseTexture, texture)?,
        mouth_texture: did(D::MouthTexture, texture)?,
        eyes_palette: did(D::EyesPalette, palette)?,
        hair_palette: did(D::HairPalette, palette)?,
        skin_palette: did(D::SkinPalette, palette)?,
    })
}

/// A held item's name as the phase messages carry it: its hidden characters and angle brackets
/// left out, cut to [`MAX_HELD_NAME_CHARS`]; none when nothing shown is left.
fn held_name(name: &str) -> Option<String> {
    use dereth_network_protocol::directory::is_shown_text;
    let kept: String = name
        .chars()
        .filter(|&c| !dereth_network_protocol::text::is_hidden(c) && c != '<' && c != '>')
        .collect();
    let cut: String = kept.trim().chars().take(MAX_HELD_NAME_CHARS).collect();
    let cut = cut.trim().to_owned();
    is_shown_text(&cut, MAX_HELD_NAME_CHARS).then_some(cut)
}

/// What a local character holds as the phase messages carry it: the items the players around it
/// see in its hands (its children), one at each place, by the place; one that cannot be carried
/// within the bounds (a place the game does not number, a setup that is no setup, a name with
/// nothing to show) is left out, and its changes beyond them are cut.
pub(super) fn held_of(w: &mut World, who: &Address, player: ObjectGuid) -> Held {
    let children = w
        .objects
        .get(player)
        .map(|o| o.wo.world_object_properties.children.clone())
        .unwrap_or_default();
    let mut items = Vec::new();
    for location in HELD_LOCATIONS {
        let mut there = children
            .iter()
            .filter(|c| u32::try_from(c.location_id) == Ok(location));
        items.extend(there.find_map(|c| held_item(w, ObjectGuid::new(c.guid), location)));
    }
    items.truncate(MAX_HELD);
    Held {
        who: who.clone(),
        items,
    }
}

/// The item `g`, held at `location`, as the phase messages carry it, if they can.
fn held_item(w: &mut World, g: ObjectGuid, location: u32) -> Option<HeldItem> {
    let o = w.objects.get(g)?;
    let (setup, placement) = (o.setup_table_id(), o.placement().map_or(0, |p| p.0));
    let scale = scale_of(o.obj_scale());
    let translucency = o
        .translucency()
        .map(f64::from)
        .filter(|t| t.is_finite() && *t > 0.0)
        .map(|t| t.min(1.0));
    if !kind::is(setup, kind::SETUP) || placement > MAX_PLACEMENT {
        return None;
    }
    let name = crate::world_objects::world_object_networking::shims::name(w, g)?;
    let name = held_name(&name)?;
    let desc = crate::dispatch::calculate_obj_desc::calculate_obj_desc(w, g);
    let most = (MAX_HELD_SUBPALETTES, MAX_HELD_TEXTURES, MAX_HELD_PARTS);
    let changes = changes_of(&desc, g, most);
    Some(HeldItem {
        location,
        placement,
        setup,
        palette: changes.palette,
        subpalettes: changes.subpalettes,
        textures: changes.textures,
        parts: changes.parts,
        scale,
        translucency,
        name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Divergence: V-phasing
    ///
    /// A motion the world shows goes as the state has it: the peaceful stance when it names none,
    /// what the body holds (a run, a gesture held for its length) as its motion with its speed
    /// unless that is 1, standing left out; and what it plays once (a forward command that is an
    /// action, and those it lists) as begun, not as its motion.
    #[test]
    fn a_motion_the_world_shows_goes_as_what_is_held_and_what_is_begun() {
        let of = |stance: u32, forward: MotionCommand, speed: f32| {
            let state = InterpretedMotionState {
                forward_command: forward,
                forward_speed: speed,
                sidestep_command: MotionCommand::SideStepLeft,
                sidestep_speed: 4000.0,
                turn_speed: 2.0,
                ..InterpretedMotionState::new()
            };
            motion_of(MotionStance(stance), &state)
        };
        let (m, began) = of(0, MotionCommand::RunForward, 2.5);
        assert_eq!(m.stance, MotionStance::NonCombat.0);
        assert_eq!(
            (m.forward, m.forward_speed),
            (Some(MotionCommand::RunForward.0), Some(2.5))
        );
        assert_eq!(
            (m.side, m.side_speed),
            (Some(MotionCommand::SideStepLeft.0), Some(MAX_SPEED)),
            "within the bounds"
        );
        assert_eq!((m.turn, m.turn_speed), (None, None), "it does not turn");
        assert!(began.is_empty());
        let magic = MotionStance::Magic.0;
        let (m, _) = of(magic, MotionCommand::MagicHeal, 1.0);
        assert_eq!(m.stance, magic);
        assert_eq!(
            (m.forward, m.forward_speed),
            (Some(MotionCommand::MagicHeal.0), None)
        );
        let (m, began) = of(magic, MotionCommand::Wave, 1.5);
        assert_eq!((m.forward, m.forward_speed), (None, None));
        assert_eq!(began, [(MotionCommand::Wave, 1.5)]);
        let (m, began) = of(magic, MotionCommand::Ready, 1.5);
        assert_eq!((m.forward, m.forward_speed), (None, None));
        assert!(began.is_empty());
    }

    /// Divergence: V-phasing
    ///
    /// A held item's name goes cut to the title rules: its hidden characters and angle brackets left
    /// out, at most 64 characters, no white space at either end; one with nothing shown left is
    /// none.
    #[test]
    fn a_held_items_name_goes_cut_to_the_title_rules() {
        assert_eq!(held_name("  Ebon <Staff>  ").as_deref(), Some("Ebon Staff"));
        assert_eq!(
            held_name("Staff\u{200B} of Flame").as_deref(),
            Some("Staff of Flame")
        );
        let long = "x".repeat(70);
        assert_eq!(held_name(&long).map(|n| n.chars().count()), Some(64));
        assert_eq!(held_name("<>"), None);
        assert_eq!(held_name("   "), None);
    }
}
