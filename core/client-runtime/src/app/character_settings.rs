//! A character's own settings, as characters come and go
//! ([`dereth_client_contract::options::character_settings`]).

use super::*;
use dereth_client_contract::options::character_settings;

impl<S: Shell> App<S> {
    /// Follow the session: the settings of the character that is in come into force once it is on
    /// its way into the world, before the world is built with them, and are saved and put away once
    /// it has left. The interface has no part in this, so a character played without a window has
    /// the same settings, and a window that opens on it later shows them.
    pub(super) fn character_settings_use_time(&mut self) {
        use dereth_client_net::client_session::SessionState;
        let playing = self.link.as_ref().is_some_and(|link| {
            matches!(
                link.net.session.state(),
                SessionState::EnteringWorld | SessionState::Playable
            )
        });
        let world = self.host_state.world_name.clone().unwrap_or_default();
        let name = self.host_state.entered_character.clone();
        self.settings_follow(name.filter(|name| playing && !name.is_empty()), &world);
    }

    /// The character that is in is `name` of `world`, or there is none.
    pub(super) fn settings_follow(&mut self, name: Option<String>, world: &str) {
        match name {
            Some(name) if !character_settings::is_in(world, &name) => {
                self.save_character_settings();
                let ini = crate::platform::files::read_to_string(&self.cfg.preferences_file)
                    .ok()
                    .map(|text| super::shutdown::profile(Some(text.as_bytes())));
                character_settings::enter(world, &name, ini.as_ref());
            }
            None if character_settings::anyone_in() => {
                self.save_character_settings();
                character_settings::leave();
            }
            _ => {}
        }
    }

    /// Save the settings of the character that is in, and nothing else of the profile: the shared
    /// ones are saved as the client closes.
    fn save_character_settings(&self) {
        let path = &self.cfg.preferences_file;
        if path.as_os_str().is_empty() || !character_settings::to_save() {
            return;
        }
        let saved = crate::platform::files::update(path, |now| {
            let mut ini = super::shutdown::profile(now);
            character_settings::save_into(&mut ini);
            Ok(ini.to_text())
        });
        if let Err(e) = saved {
            tracing::warn!("saving the character's settings failed: {e}");
        }
    }
}
