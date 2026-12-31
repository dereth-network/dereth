//! The frame's extension step: installing a frame hook, running it, and the plugin audit answer.

use super::*;

impl<S: Shell> App<S> {
    /// Call `told` with how many players a world says it has, each time it says so at login
    /// (`0xF7E1 Login_WorldInfo`). The runtime names nothing that listens.
    pub fn on_world_players(&mut self, told: Box<dyn FnMut(u32)>) {
        self.world_players = Some(told);
    }

    /// Install the frame's extension step (see [`crate::frame_hook`]), replacing any installed
    /// before; answers the one it replaced.
    pub fn install_frame_hook(
        &mut self,
        hook: Box<dyn crate::frame_hook::FrameHook>,
    ) -> Option<Box<dyn crate::frame_hook::FrameHook>> {
        self.hook_chat.clear();
        self.hook_outcomes.clear();
        self.frame_hook.replace(hook)
    }

    /// Take the installed frame hook out; the frame runs without one from then on.
    pub fn remove_frame_hook(&mut self) -> Option<Box<dyn crate::frame_hook::FrameHook>> {
        self.hook_chat.clear();
        self.hook_outcomes.clear();
        self.interaction.set_extension_verbs(Vec::new());
        self.hook_messages.clear();
        if let Some(link) = self.link.as_mut() {
            link.net.session.keep_sent(false);
        }
        // With no hook there is no floor under the world's light.
        if let Some(mut scene) = self.present.scene_mut(self.world.as_mut()) {
            scene.set_ambient_floor(0);
        }
        self.frame_hook.take()
    }

    /// The installed frame hook.
    #[must_use]
    pub fn frame_hook(&self) -> Option<&dyn crate::frame_hook::FrameHook> {
        self.frame_hook.as_deref()
    }

    /// The installed frame hook, mutably.
    pub fn frame_hook_mut(&mut self) -> Option<&mut (dyn crate::frame_hook::FrameHook + 'static)> {
        self.frame_hook.as_deref_mut()
    }

    /// Keep lines for the frame hook, while there is one.
    pub(super) fn gather_hook_chat(
        &mut self,
        lines: Vec<dereth_client_contract::chat::interface::ChatMessage>,
    ) {
        if self.frame_hook.is_some() {
            self.hook_chat.extend(lines);
        }
    }

    /// Run the installed frame hook, and apply what it asked for.
    /// What the window and its drawing show this frame, for the frame hook: the object under the
    /// pointer, the window, whether the player is typing or pointing at the interface, the radar's
    /// place, and the camera the world is drawn with (the same viewer, field of view and viewport a click picks
    /// with, so a place the camera projects lands where [`Self::screen_point`] says).
    pub(super) fn hook_screen_facts(&self, shell: &mut S) -> crate::frame_hook::ScreenFacts {
        let (width, height) = self.present.size();
        let over_interface = self.last_cursor.is_some_and(|(x, y)| {
            #[allow(clippy::cast_possible_truncation)] // window pixels
            let at = (x as i32, y as i32);
            !shell.pointer_over_game_view(at)
        });
        let pick = Some(self.interaction.pick.click_object().0).filter(|id| id.0 != 0);
        crate::frame_hook::ScreenFacts {
            pick,
            foreground: self.pump.state.is_active_app,
            // Focus can arrive after a restore or before the zero-size
            // event. Match what actually suppresses drawing in this frame.
            minimized: self.window_has_no_extent || self.detached,
            width,
            height,
            typing: shell.typing(),
            over_interface,
            camera: self.hook_camera(),
            radar: shell.radar_rect(),
        }
    }

    /// The camera the world is drawn with, in the frame of the player's landblock; none with no
    /// world drawn.
    fn hook_camera(&self) -> Option<crate::frame_hook::CameraFacts> {
        let world = self.world.as_ref()?;
        let character = world.character.as_ref()?;
        let scene = self.present.scene(Some(world))?;
        let pick = scene.as_pick_scene();
        let viewer = pick.viewer();
        let screen = self.present.size();
        let fov = pick.fov_y_rad(screen);
        let vp = self.interaction.device_viewport(screen);
        let view = scene.view_params(screen.0, screen.1);
        // The drawing's space is the viewer's block's; the player's block's is moved from it by
        // whole blocks.
        let player = character.position();
        let drawn = character.render_frame_of(player).origin;
        let o = dereth_primitives::frame::V3::sub(viewer.origin, drawn);
        let origin = [
            o.x + player.frame.origin.x,
            o.y + player.frame.origin.y,
            o.z + player.frame.origin.z,
        ];
        let (xa, ya, za) = crate::pick_geometry::viewer_axes(&viewer);
        let a = |v: dereth_primitives::Vec3| [v.x, v.y, v.z];
        Some(crate::frame_hook::CameraFacts::new(
            origin,
            (a(xa), a(ya), a(za)),
            fov,
            (view.znear, view.zfar),
            [vp.x, vp.y, vp.width, vp.height],
        ))
    }

    pub(super) fn run_frame_hook(&mut self, screen: Option<&crate::frame_hook::ScreenFacts>) {
        let Some(mut hook) = self.frame_hook.take() else {
            return;
        };
        let chat = std::mem::take(&mut self.hook_chat);
        let outcomes = std::mem::take(&mut self.hook_outcomes);
        let mut messages = std::mem::take(&mut self.hook_messages);
        if let Some(link) = self.link.as_mut() {
            messages.extend(
                link.net
                    .session
                    .take_sent()
                    .into_iter()
                    .map(crate::frame_hook::WireMessage::sent),
            );
        }
        let typed = self.interaction.take_extension_commands();
        let locked = self.objects.take_hook_lock_answers();
        let account = self
            .link
            .as_ref()
            .map(|link| link.net.characters().account.clone())
            .filter(|a| !a.is_empty());
        let session = self.hook_session_facts();
        // The light the world is drawn with, as the last frame left it.
        let light = self
            .present
            .scene(self.world.as_ref())
            .and_then(|s| s.world_light());
        let mut output = {
            let view = self.hud.view(&self.objects);
            let player = self
                .world
                .as_ref()
                .and_then(|w| w.character.as_ref())
                .map(crate::character::Character::position);
            let body = self
                .world
                .as_ref()
                .and_then(|w| w.character.as_ref())
                .map(crate::frame_hook::BodyMotion::of);
            // Lines of sight are swept through the body's own world.
            let sight = self
                .world
                .as_mut()
                .and_then(|w| w.character.as_mut())
                .map(|c| crate::sight::Sight::new(&mut c.world, c.handle));
            let places = crate::frame_hook::StreamPlaces {
                player,
                objects: &self.objects,
                autorun: self.char_input.auto_run,
                sight: sight.as_ref(),
            };
            let mut frame = crate::frame_hook::HookFrame::new(
                &view,
                &self.objects.world,
                self.interaction.command_table(),
                self.timer.cur_time,
                self.timer.elapsed(),
                &chat,
                &typed,
            )
            .with_outcomes(&outcomes)
            .with_locked(&locked)
            .with_messages(&messages)
            .with_session(self.host_state.world_name.as_deref(), account.as_deref())
            .with_pregame(&session)
            .with_places(&places)
            .with_travel(
                &self.travel_status,
                (!self.travel.store().world.is_empty()).then(|| self.travel.store()),
            )
            .with_world_places(
                (!self.travel.places().world.is_empty()).then(|| self.travel.places()),
            )
            .with_map_places(self.map_places.as_deref().map(Vec::as_slice))
            .with_screen(screen)
            .with_attack_ready(self.interaction.ready_for_attack(&self.objects.world))
            .with_body(body)
            .with_light(light)
            .with_control(
                // The player's own movement since the hook last ran, carried out or still to be
                // offered, under any interface.
                self.player_moves != self.hook_player_moves || self.actions.player_movement(),
                // The server took control of the character's movement since the hook last ran.
                // (Being under its control is a latch the player's next movement lifts, set
                // with the character standing still after a teleport; the taking is the event.)
                self.movement.lists.control_losses != self.hook_control_losses,
            );
            hook.step(&mut frame);
            frame.into_output()
        };
        // The server can remove the character before its logout acknowledgment reaches
        // us. Still deliver messages and UI updates, but never start another swing or
        // movement during that interval.
        if self.duties.leaving_world || self.script == EnterWorldScript::LoggingOff {
            output.release_character();
        }
        let requests = output.take_marked_requests();
        self.hook_control_losses = self.movement.lists.control_losses;
        self.hook_player_moves = self.player_moves;
        // The client keeps the frame's messages only while the hook reads them.
        if let Some(link) = self.link.as_mut() {
            link.net.session.keep_sent(hook.wants_messages());
        }
        self.apply_hook_nav(&output.nav);
        // The floor under the world's light, drawn from this frame on.
        if let Some(mut scene) = self.present.scene_mut(self.world.as_mut()) {
            scene.set_ambient_floor(output.light_floor);
        }
        // A plugin's sounds, through the client's own mixer; with no sound, nothing.
        if let Some(audio) = self.audio.as_mut() {
            for sound in &output.sounds {
                audio.play_plugin_sound(&sound.sample, sound.volume);
            }
        }
        // A plugin's camera controls, offered next frame as the keys' own presses.
        for &(key, down) in &output.camera {
            let id = key.action();
            self.actions
                .note_steering(crate::actions::Steering::Camera(id, down));
            self.actions.inject(if down {
                crate::actions::Action::begin(id)
            } else {
                crate::actions::Action::end(id)
            });
        }
        for r in output.travel {
            self.travel.request(r);
        }
        self.apply_hook_session(&output.session, output.logout_notice, session.phase);
        // A hidden line is taken out of the chat windows' queue: the last queued copy of it, since
        // this frame's lines are the queue's newest.
        for &i in &output.hidden {
            let line = &chat[i];
            if let Some(pos) = self.hud.pending_chat.iter().rposition(|(_, m)| m == line) {
                self.hud.pending_chat.remove(pos);
            }
        }
        self.hud.pending_spew.extend(output.printed.iter().cloned());
        self.hud
            .pending_chat
            .extend(output.printed.into_iter().map(|m| (None, m)));
        if !requests.is_empty() {
            self.interaction.queue_marked(requests);
        }
        if let Some(verbs) = output.verbs {
            self.interaction.set_extension_verbs(verbs);
        }
        self.frame_hook = Some(hook);
    }

    /// Where a place in the world falls on the screen this frame, in back-buffer pixels: the
    /// inverse of the selection ray (the same viewer, field of view and game viewport), so a mark
    /// drawn there sits on what a click there would pick. `None` behind the camera, outside the
    /// game view, or with no world drawn.
    #[must_use]
    pub fn screen_point(&self, pos: &dereth_primitives::Position) -> Option<(f32, f32)> {
        self.screen_point_depth(pos, 0.0).map(|(x, y, _)| (x, y))
    }

    /// Where a place in the world falls in the world's own drawing space this frame (Z up), for a
    /// mark drawn in the world. `None` with no world drawn.
    #[must_use]
    pub fn render_point(&self, pos: &dereth_primitives::Position) -> Option<[f32; 3]> {
        let at = self
            .world
            .as_ref()?
            .character
            .as_ref()?
            .render_frame_of(*pos)
            .origin;
        Some([at.x, at.y, at.z])
    }

    /// [`Self::screen_point`] with the place's depth as the world's drawing stores it (0 at the
    /// near plane, 1 at the far one), so something drawn there can be tested against the world.
    /// The depth is taken `toward` metres nearer the camera, so that a label is not hidden by
    /// the very thing it names.
    #[must_use]
    pub fn screen_point_depth(
        &self,
        pos: &dereth_primitives::Position,
        toward: f32,
    ) -> Option<(f32, f32, f32)> {
        let world = self.world.as_ref()?;
        let at = world.character.as_ref()?.render_frame_of(*pos).origin;
        let scene = self.present.scene(Some(world))?;
        let pick = scene.as_pick_scene();
        let viewer = pick.viewer();
        let screen = self.present.size();
        let fov = pick.fov_y_rad(screen);
        let vp = self.interaction.device_viewport(screen);
        let (xa, ya, za) = crate::pick_geometry::viewer_axes(&viewer);
        let d = dereth_primitives::frame::V3::sub(at, viewer.origin);
        let (x, y, z) = (d.dot(xa), d.dot(ya), d.dot(za));
        if y < 0.5 {
            return None;
        }
        #[allow(clippy::cast_precision_loss)] // viewport extents are small integers
        let (half_w, half_h) = (
            (vp.width as f32 - 1.0) * 0.5,
            (vp.height as f32 - 1.0) * 0.5,
        );
        let vdst = half_h / dereth_primitives::num::math::tanf(fov * 0.5);
        let (px, py) = (x * vdst / y + half_w, -z * vdst / y + half_h);
        // The perspective projection's depth: `q (1 - near / y)`, `q = far / (far - near)`.
        let view = scene.view_params(screen.0, screen.1);
        let q = view.zfar / (view.zfar - view.znear);
        let depth = (q * (1.0 - view.znear / (y - toward).max(view.znear))).clamp(0.0, 1.0);
        #[allow(clippy::cast_precision_loss)]
        let inside = (0.0..vp.width as f32).contains(&px) && (0.0..vp.height as f32).contains(&py);
        #[allow(clippy::cast_precision_loss)]
        inside.then_some((vp.x as f32 + px, vp.y as f32 + py, depth))
    }

    /// The session's phase and the account's characters, for the frame hook.
    fn hook_session_facts(&self) -> crate::frame_hook::SessionFacts {
        let Some(link) = self.link.as_ref() else {
            return crate::frame_hook::SessionFacts::default();
        };
        crate::frame_hook::SessionFacts {
            phase: crate::frame_hook::SessionPhase::of(link.net.session_state()),
            characters: link
                .net
                .characters()
                .characters
                .iter()
                .map(|c| (c.gid, c.name.clone()))
                .collect(),
            portal_space: self.teleport.teleport_in_progress(),
            // The interface says when its character creation screens are up
            // (`UiRequest::CharacterCreation`).
            creating_character: self.duties.creating_character,
        }
    }

    /// Movements a host asks of the player's character outside its frame hook, applied as the
    /// hook's are ([`Self::apply_hook_nav`]).
    pub fn steer(&mut self, requests: &[crate::frame_hook::NavRequest]) {
        self.apply_hook_nav(requests);
    }

    /// The frame hook's movements, applied to the player's character as a player's turning and
    /// run lock are: a turn goes through the turn-to-heading movement, and a heading set at once
    /// is set on the body, each reported to the server by the position report alone, as neither
    /// changes what the body holds; the run lock is turned over by its own action when, at the
    /// movement stage, it is not already in the state asked.
    fn apply_hook_nav(&mut self, requests: &[crate::frame_hook::NavRequest]) {
        use crate::frame_hook::NavRequest;
        for r in requests {
            match *r {
                NavRequest::Face(heading) => {
                    self.actions
                        .note_steering(crate::actions::Steering::Face(heading));
                    // The turn-to-heading turns the body without changing what it holds, so it
                    // tells the server nothing of its own: the heading reaches it with the next
                    // position report.
                    if let Some(mut world) = self
                        .present
                        .scene_mut(self.world.as_mut())
                        .filter(|_| self.pending_scene.is_none())
                    {
                        if let Some(c) = world.world_mut().character.as_mut() {
                            c.turn_to_heading(heading.rem_euclid(360.0));
                        }
                    }
                }
                NavRequest::Heading(heading) => self.steer_heading(heading.rem_euclid(360.0)),
                // The client's own steering: the game's run lock, whatever the interface makes
                // of the player's keys, as a wanted state the movement stage settles.
                NavRequest::Autorun(on) => self.actions.steer_run_lock(on),
                NavRequest::Sit(down) => {
                    use dereth_client_contract::actions::movement as m;
                    let stance = if down { m::SIT } else { m::READY };
                    self.actions.steer(crate::actions::Action::begin(stance));
                }
                NavRequest::Hold(key, down) => {
                    // The client's own steering too: the control's press or release reaches the
                    // movement step as the game's own movement, the jump's charge and leap
                    // included.
                    let id = key.action();
                    self.actions.steer(if down {
                        crate::actions::Action::begin(id)
                    } else {
                        crate::actions::Action::end(id)
                    });
                }
                NavRequest::CancelJump => {
                    let now = dereth_primitives::LocalTime(self.timer.cur_time);
                    if self.objects.world.combat.jump_power_level(now) > 0.0
                        || self.objects.world.combat.jump_pending
                    {
                        self.actions
                            .note_steering(crate::actions::Steering::PutDownJump);
                        crate::jump::finish(
                            &mut self.objects.world.combat,
                            self.world.as_ref().and_then(|w| w.character.as_ref()),
                        );
                    }
                }
            }
        }
    }

    /// A heading the client's own steering sets at once, a journey's or a plugin's. Nothing the
    /// body holds changes, so no movement event is sent: the server learns the heading from the
    /// next position report (within a second, or at once on a cell change).
    pub(super) fn steer_heading(&mut self, heading: f32) {
        if let Some(c) = self
            .world
            .as_mut()
            .and_then(|w| w.character.as_mut())
            .filter(|_| self.pending_scene.is_none())
        {
            c.face_heading(heading);
        }
    }

    /// The frame hook's pre-game operations: entering the world as a character, logging off, and
    /// quitting (after the log-off, when a character is in the world). `notice` is what the
    /// character screen shows after a log-off.
    pub(super) fn apply_hook_session(
        &mut self,
        requests: &[crate::frame_hook::SessionRequest],
        notice: Option<dereth_client_contract::pregame::PluginNotice>,
        phase: crate::frame_hook::SessionPhase,
    ) {
        use crate::frame_hook::{SessionPhase, SessionRequest};
        if self.hook_quit_pending && phase != SessionPhase::InWorld {
            self.hook_quit_pending = false;
            self.done();
        }
        for r in requests {
            match *r {
                SessionRequest::LogOn(gid) => {
                    if phase == SessionPhase::CharacterSelect {
                        self.run_character_actions(vec![
                            dereth_client_contract::pregame::CharacterAction::LogOn(gid),
                        ]);
                    }
                }
                SessionRequest::LogOff => {
                    if phase == SessionPhase::InWorld {
                        self.host_state.plugin_notice.clone_from(&notice);
                        self.log_off_character();
                    }
                }
                SessionRequest::Quit => {
                    if phase == SessionPhase::InWorld {
                        self.log_off_character();
                        self.hook_quit_pending = true;
                    } else {
                        self.done();
                    }
                }
            }
        }
    }

    /// Answer `Admin_QueryPluginList` (`0x02AE`) and `Admin_QueryPlugin` (`0x02B1`): the installed
    /// frame hook's answer, or, without one, retail's answer when no third-party interface runs.
    pub(super) fn answer_plugin_audit(
        &mut self,
        event: &dereth_client_net::client_session::SessionEvent,
    ) {
        let Some(reply) = crate::frame_hook::audit_reply(event, self.frame_hook.as_deref()) else {
            return;
        };
        let sent = self.link.as_mut().map(|l| match &reply {
            crate::frame_hook::AuditReply::List(m) => l.net.session.send_action(m),
            crate::frame_hook::AuditReply::One(m) => l.net.session.send_action(m),
        });
        if let Some(Err(e)) = sent {
            tracing::warn!("the plugin audit answer could not be sent: {e}");
        }
    }
}
