//! `resetproperty`: a server property put back to its default, its stored value deleted, so it
//! follows the default from then on. Not ACE (V-only-changed-settings-are-stored).
//!
//! The shard keeps a row only for a property an operator changed; every other property is the
//! server's own default. `resetproperty` is how a changed one goes back: at once, of any kind
//! (`modifybool`, `modifylong`, `modifydouble` and `modifystring` each take one kind). The first
//! start after a shard held every default lists the rows it kept with this command.

use empyrean_entity::enums::{AccessLevel, ChatMessageType};
use empyrean_net::SessionId;
use empyrean_world::managers::{player_manager, property_manager};
use empyrean_world::World;

use crate::command_handler_attribute::CommandHandlerAttribute;
use crate::command_handler_flag::CommandHandlerFlag;
use crate::command_handler_info::CommandHandlerInfo;
use crate::handler_common::session_player;
use crate::handlers::command_handler_helper::write_output_info;

/// The `resetproperty` row (a new name, added after ACE's rows).
#[must_use]
pub fn command_handlers() -> Vec<CommandHandlerInfo> {
    let (handler, handler_name) = crate::handler!(handle_reset_property);
    vec![CommandHandlerInfo {
        handler,
        handler_name,
        attribute: CommandHandlerAttribute::with_count(
            "resetproperty",
            AccessLevel::Admin,
            CommandHandlerFlag::None,
            1,
            "Puts a server property back to its default and deletes its stored value",
            "resetproperty (string)",
        ),
    }]
}

/// `resetproperty (string)`: the property back to its default, at once.
pub fn handle_reset_property(w: &mut World, session: Option<SessionId>, parameters: &[String]) {
    let key = &parameters[0];
    let Some(default) = property_manager::reset(w, key) else {
        write_output_info(
            w,
            session,
            "Unknown property was not reset. Type showprops for a list of properties.",
            ChatMessageType::Broadcast,
        );
        return;
    };
    write_output_info(
        w,
        session,
        &format!("{key} is back to its default, {default}."),
        ChatMessageType::Broadcast,
    );
    let issuer = session.map(|s| session_player(w, s));
    player_manager::broadcast_to_audit_channel(
        w,
        issuer,
        &format!("Reset server property {key} to its default, {default}"),
    );
    // as `modifybool` does for these two
    if key == "pk_server" || key == "pkl_server" {
        let enabled = property_manager::get_bool(w, key, false, true).item;
        player_manager::update_pk_status_for_all_players(w, key, enabled);
    }
}
