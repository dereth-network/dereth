//! The drawing half given up and taken back while the session goes on.
//!
//! The world is built for the presentation that shows it, so another presentation builds it again
//! around the player, in the same frame. What moves goes on from where it was: each object's
//! motion, and the player's body, camera and keys, are carried over from the world let go.

use super::*;

/// How a session's character does, for a list of sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionNow {
    pub level: i32,
    /// Now, and at most.
    pub health: (u32, u32),
    pub stamina: (u32, u32),
    pub mana: (u32, u32),
    /// The coordinates outdoors, empty indoors.
    pub place: String,
    pub fighting: bool,
}

impl<S: Shell> App<S> {
    /// Whether nothing is drawn because the drawing half was given up.
    #[must_use]
    pub const fn detached(&self) -> bool {
        self.detached
    }

    /// Whether the window only shows the session.
    #[must_use]
    pub const fn watching(&self) -> bool {
        self.watching
    }

    /// Only show the session in its window from now on, or let the window play it again.
    pub fn set_watching(&mut self, shell: &mut S, watching: bool) {
        if watching && !self.watching {
            // What is held down is let go of.
            let now = self.clock.tick_ms();
            self.handle_window_event(shell, &HostEvent::Focused(false), now);
        }
        self.watching = watching;
    }

    /// Have the window's title name the character in the world and say whether the window only
    /// shows the session, when either is another than it says.
    pub(super) fn keep_title(&mut self) {
        let world = &self.objects.world;
        let character = world
            .player
            .and_then(|p| Some(world.weenie(p)?.pwd.name.as_str()))
            .unwrap_or_default();
        // One just opened has its program's own title, which names no character.
        let said = self.titled.as_ref();
        let (who, watching) = said.map_or(("", false), |(who, watching)| (who.as_str(), *watching));
        if who == character && watching == self.watching {
            return;
        }
        let title = self.cfg.window_title_in_world(character, self.watching);
        self.titled = Some((character.to_owned(), self.watching));
        self.window.set_title(&title);
    }

    /// Bring the window in front of the others, out of the task bar if it is there.
    pub fn bring_window_to_front(&self) {
        self.window.bring_to_front();
    }

    /// How the character does; `None` before it is in the world.
    #[must_use]
    pub fn session_now(&self) -> Option<SessionNow> {
        use dereth_client_contract::{GameView, Vital};
        const LEVEL: u32 = 0x19;
        let view = self.hud.view(&self.objects);
        let player = view.player()?;
        let of = |which| view.vital(player, which).unwrap_or_default();
        Some(SessionNow {
            level: view.int_stat(player, LEVEL).unwrap_or_default(),
            health: of(Vital::Health),
            stamina: of(Vital::Stamina),
            mana: of(Vital::Mana),
            place: self
                .hud
                .coords
                .map(|(ns, ew)| {
                    dereth_client_model::quests::location_string(f64::from(ns), f64::from(ew))
                })
                .unwrap_or_default(),
            fighting: view.combat_mode() != dereth_client_contract::combat_mode::NONCOMBAT,
        })
    }

    /// Whether the connection is over, and if so whether it was lost: the server went silent or the
    /// connection failed, and nobody logged off, was refused or was sent away.
    pub fn disconnected(&mut self) -> Option<bool> {
        use dereth_client_net::client_session::{DisconnectReason, SessionState};
        match self.network_mut()?.session_state() {
            SessionState::Disconnected(why) => Some(matches!(
                why,
                DisconnectReason::ServerDied | DisconnectReason::Transport(_)
            )),
            _ => None,
        }
    }

    /// Whether the server never answered this client's login.
    pub fn unanswered(&self) -> bool {
        self.connect_failure.is_some()
            && self.last_net_error
                == Some(dereth_transport::conn::NetErrorCode::ClientTimedOutServer)
    }

    /// The character's name and the world's, empty while they are not known.
    #[must_use]
    pub fn session_names(&self) -> (String, String) {
        let character = self
            .objects
            .world
            .player
            .and_then(|p| Some(self.objects.world.weenie(p)?.pwd.name.clone()))
            .unwrap_or_default();
        (
            character,
            self.host_state.world_name.clone().unwrap_or_default(),
        )
    }

    /// Show the session through `present` from the next frame on, and answer the presentation it
    /// was shown through. Its pictures are the caller's to have uploaded again.
    pub fn swap_presentation(&mut self, present: Box<S::Present>) -> Box<S::Present> {
        let carried = self
            .world
            .take()
            .filter(|w| w.character.is_some() && self.pending_scene.is_none());
        self.reset_world_view();
        self.perf_font = false;
        if carried.is_some() {
            self.objects.create_again();
        }
        self.carried_world = carried;
        std::mem::replace(&mut self.present, present)
    }

    /// Give up the window: it is the caller's to close, and the session goes on without one.
    pub fn give_up_window(&mut self, shell: &mut S) -> Box<dyn WindowHost> {
        // What was held down is let go of: no key's release reaches a window that is closed.
        let now = self.clock.tick_ms();
        self.handle_window_event(shell, &HostEvent::Focused(false), now);
        if !self.applied_full_screen {
            self.window_rect = self.window.window_rect().or(self.window_rect);
        } else if let Some(rect) = self.windowed_rect_before_full_screen {
            self.window_rect = Some(rect);
        }
        let (w, h) = self.window.client_size();
        std::mem::replace(
            &mut self.window,
            Box::new(crate::platform::window::NullWindow::new(w, h)),
        )
    }

    /// Take a window that has just been opened, and give it the place, the size and the full
    /// screen the last one had.
    pub fn take_window(&mut self, shell: &mut S, window: Box<dyn WindowHost>) {
        self.window = window;
        self.titled = None;
        self.window_has_no_extent = false;
        self.offer_window_options();
        if let Some(metrics) = self.window.frame_metrics() {
            self.frame_metrics = metrics;
        }
        // One held at the login size opens at it.
        if self.window.player_sizes_window() && !self.use_forced_resolution {
            let (w, h) = self.windowed_size.unwrap_or(self.unforced_resolution);
            // Its new size arrives as one the player gives it does.
            self.window.request_inner_size(w, h);
        }
        if let Some(rect) = self.window_rect {
            self.window.set_outer_position(rect.left, rect.top);
        }
        self.applied_full_screen = false;
        self.applied_resolution = (self.cfg.width, self.cfg.height);
        let now = self.clock.tick_ms();
        self.pump.on_window_created(now);
        self.apply_changed_display_presentation(shell);
        let (w, h) = self.present.size();
        shell.set_display((
            i32::try_from(w).unwrap_or(i32::MAX),
            i32::try_from(h).unwrap_or(i32::MAX),
        ));
    }

    /// Let the sound and the preparation of the looks go with the drawing half, and pace the
    /// session as one nobody sees.
    pub fn rest_detached(&mut self) {
        self.detached = true;
        self.audio = None;
        self.object_identity = None;
    }

    /// Bring back what [`Self::rest_detached`] let go.
    pub fn wake_attached(&mut self) {
        self.detached = false;
        self.start_sound();
        self.object_identity = self.start_object_identity();
    }

    /// Give the world built this frame the motion of the one it stands in for, once its objects
    /// are in it.
    pub(super) fn resume_carried_world(&mut self) {
        if self.pending_scene.is_some() {
            return;
        }
        let (Some(mut old), Some(ws)) = (self.carried_world.take(), self.world.as_mut()) else {
            return;
        };
        let mut resumed = 0_usize;
        for (id, was) in std::mem::take(&mut old.objects) {
            if let Some(o) = ws.objects.get_mut(&id) {
                if o.sim.driver.borrow().part_array.parts.len()
                    == was.sim.driver.borrow().part_array.parts.len()
                {
                    o.sim.driver.swap(&was.sim.driver);
                    resumed += 1;
                }
            }
        }
        if let (Some(c), Some(was)) = (ws.character.as_mut(), old.character.take()) {
            c.resume(was, dereth_primitives::LocalTime(self.timer.cur_time));
        }
        tracing::info!(
            "the world is built again: {resumed} of {} object(s) go on as they were",
            ws.objects.len()
        );
    }
}
