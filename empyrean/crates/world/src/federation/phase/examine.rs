//! What a player may do with a phantom: select it, examine it, and nothing else.

use empyrean_entity::enums::{IdentifyResponseFlags, PropertyDataId, PropertyInt, PropertyString};
use empyrean_entity::ObjectGuid;
use empyrean_net::GameMessageGroup;

use super::{sight, tell_player, EXAMINE_TEXT, EXAMINE_WORLD, ON_ANOTHER_WORLD};
use crate::managers::player_manager;
use crate::network::game_event::game_event_message::{game_event_message, session_data};
use crate::network::game_event::game_event_type::GameEventType;
use crate::network::game_messages::game_message::{enqueue_send, BinaryWriter};
use crate::network::structure::appraise_info::{self, AppraiseInfo};
use crate::World;

/// Whether `id` names a phantom: its stand-in id, or the id of an item it holds.
pub(super) fn is_phantom(w: &World, id: u32) -> bool {
    w.federation.phase.phantoms.named(id).is_some()
}

/// The slot of the phantom `id` names (its stand-in id, or the id of an item it holds), when
/// `player`'s client holds it: a player is answered for a phantom only when shown it, and any
/// other id is the world's, which has no object for it.
pub(super) fn shown_to(w: &World, player: ObjectGuid, id: u32) -> Option<usize> {
    let slot = w.federation.phase.phantoms.named(id)?;
    sight::holds(w, player.full(), slot).then_some(slot)
}

/// The player is told what it reached for is on another world ([`super::answered`]).
pub(super) fn on_another_world(w: &mut World, player: ObjectGuid) {
    tell_player(w, player, ON_ANOTHER_WORLD);
}

/// See [`super::appraise`].
pub(super) fn appraise(w: &mut World, player: ObjectGuid, id: u32) -> bool {
    let Some(slot) = shown_to(w, player, id) else {
        return false;
    };
    // What the player examined before is let go, as for any object examined: a command that acts on
    // the last one examined finds none.
    if let Some(o) = w.objects.get_mut(player) {
        o.set_requested_appraisal_target(None);
        o.set_current_appraisal_target(None);
    }
    let (Some(info), Some(session)) = (info_of(w, slot), player_manager::player_session(w, player))
    else {
        return true;
    };
    let mut msg = game_event_message(
        GameEventType::IdentifyObjectResponse,
        GameMessageGroup::UIQueue,
        session_data(w, session),
    );
    msg.data.write_u32(id);
    appraise_info::write(&mut msg.data, &info);
    enqueue_send(w, session, msg);
    true
}

/// The appraisal of the phantom in `slot`.
fn info_of(w: &World, slot: usize) -> Option<AppraiseInfo> {
    let p = w.federation.phase.phantoms.get(slot)?;
    // The world's name as the hub gave it, fit to show; its slug where the hub gave none.
    let slug = p.who.world();
    let named = w.federation.worlds.get(slug);
    let named = named.map(|i| dereth_network_protocol::text::sanitize_line(&i.name));
    let world = named
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| slug.to_owned());
    let mut info = AppraiseInfo {
        flags: IdentifyResponseFlags::StringStatsTable,
        success: true,
        ..AppraiseInfo::default()
    };
    let strings = &mut info.properties_string;
    strings.insert(PropertyString::GearPlatingName, p.who.name().to_owned());
    strings.insert(
        PropertyString::ShortDesc,
        format!("{EXAMINE_TEXT}\n{EXAMINE_WORLD}{world}"),
    );
    let Some(d) = &p.details else {
        return Some(info);
    };
    if let Some(title) = &d.title {
        strings.insert(PropertyString::Template, title.clone());
    }
    let groups = w.dats.portal_dat().try_char_gen();
    let heritage = d.heritage.and_then(|h| {
        groups?
            .heritage_groups
            .get(&u32::from(h))
            .map(|g| g.name.clone())
    });
    if let Some(heritage) = heritage {
        strings.insert(PropertyString::HeritageGroup, heritage);
    }
    for (property, value) in [
        (PropertyInt::Level, d.level),
        (PropertyInt::Gender, d.gender.map(u32::from)),
    ] {
        if let Some(v) = value.and_then(|v| i32::try_from(v).ok()) {
            info.properties_int.insert(property, v);
            info.flags |= IdentifyResponseFlags::IntStatsTable;
        }
    }
    if let Some(face) = d.face {
        for (property, id) in [
            (PropertyDataId::EyesTexture, face.eyes_texture),
            (PropertyDataId::NoseTexture, face.nose_texture),
            (PropertyDataId::MouthTexture, face.mouth_texture),
            (PropertyDataId::HairPalette, face.hair_palette),
            (PropertyDataId::EyesPalette, face.eyes_palette),
            (PropertyDataId::SkinPalette, face.skin_palette),
        ] {
            info.properties_did.insert(property, id);
        }
        info.flags |= IdentifyResponseFlags::DidStatsTable;
    }
    Some(info)
}

/// See [`super::health`].
pub(super) fn health(w: &mut World, player: ObjectGuid, id: u32) -> bool {
    use crate::network::game_event::events::game_event_update_health::game_event_update_health;
    // What the player selected now, as phasing keeps it: a phantom its client holds (an item one
    // holds selects its holder), or nothing of phasing's.
    let shown = shown_to(w, player, id);
    let selected = shown
        .and_then(|slot| w.federation.phase.phantoms.get(slot))
        .and_then(|p| p.body.id)
        .map_or(0, |id| id.0);
    sight::selects(w, player.full(), selected);
    if shown.is_none() {
        return false;
    }
    // The creature selected before is let go, as for any selection the world holds no creature for.
    crate::world_objects::player::handle_action_query_health(w, player, 0);
    if let Some(o) = w.objects.get_mut(player) {
        o.set_mana_query_target(None);
    }
    if let Some(session) = player_manager::player_session(w, player) {
        let msg = game_event_update_health(session_data(w, session), id, 1.0);
        enqueue_send(w, session, msg);
    }
    true
}
