//! `backup-world`: a backup of the players and accounts now, as the server makes one a day. Not ACE
//! (V-daily-backup).
//!
//! What `save-world` saves is saved first, so the backup holds the world as it is and not as it
//! was at the players' last save. The copy itself is made on a thread of its own, and the world
//! keeps running meanwhile. It is kept and counted with the daily ones.

use empyrean_entity::enums::{AccessLevel, ChatMessageType};
use empyrean_net::SessionId;
use empyrean_world::World;

use super::save_world;
use crate::command_handler_attribute::CommandHandlerAttribute;
use crate::command_handler_flag::CommandHandlerFlag;
use crate::command_handler_info::CommandHandlerInfo;
use crate::handlers::command_handler_helper::{write_output_error, write_output_info};

/// The `backup-world` row (a new name, added after ACE's rows).
#[must_use]
pub fn command_handlers() -> Vec<CommandHandlerInfo> {
    let (handler, handler_name) = crate::handler!(handle_backup_world);
    vec![CommandHandlerInfo {
        handler,
        handler_name,
        attribute: CommandHandlerAttribute::with_count(
            "backup-world",
            AccessLevel::Admin,
            CommandHandlerFlag::None,
            0,
            "Backs up the players and accounts now, as the server does once a day, and keeps the world running.",
            "",
        ),
    }]
}

/// `backup-world`: saves what `save-world` saves, then asks for the backup and says how it went.
pub fn handle_backup_world(w: &mut World, session: Option<SessionId>, _parameters: &[String]) {
    if w.back_up.is_none() {
        write_output_error(
            w,
            session,
            "This server makes no backups.",
            ChatMessageType::Broadcast,
        );
        return;
    }
    save_world::save_all(w, session, |w, session| {
        write_output_info(w, session, "Backing up...", ChatMessageType::Broadcast);
        let Some(back_up) = &w.back_up else { return };
        (back_up.0)(Box::new(move |w, said| match said {
            Ok(said) => write_output_info(w, session, &said, ChatMessageType::Broadcast),
            Err(why) => write_output_error(w, session, &why, ChatMessageType::Broadcast),
        }));
    });
}
