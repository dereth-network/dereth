//! Portal transitions and authoritative player placement.

use super::*;

impl<S: Shell> App<S> {
    /// Hand the teleport state the player's own states the object stream accepted, in order: one
    /// with the hidden bit clear ends a wait for a teleport. After each message the session
    /// delivers, and once a frame for any a queued message delivered when its object arrived.
    pub(super) fn teleport_take_player_states(&mut self) {
        for state in self.objects.take_player_states() {
            self.teleport.player_state_set(state);
        }
    }

    /// The teleport animation's per-frame step, inside frame step 7.
    ///
    /// Three things reach the rest of the client from here and nothing else does: the world stops
    /// being drawn, the projection's field-of-view distance is overridden, and
    /// the two portal sounds are played. Everything is a function of the teleport state; nothing
    /// accumulates per frame. (A teleport that releases the landscape hides the world as it lands,
    /// in `player_teleport_use_time`; this step then says whether it stays hidden.)
    pub fn teleport_use_time(&mut self, shell: &S) {
        self.duties.teleport_ticked = true;
        let now = self.timer.cur_time;
        let before = (self.teleport.tunnels_played, self.teleport.anim.state);
        let was_teleporting = self.teleport.anim.teleport_in_progress;
        self.teleport.anim_use_time(now, self.game_view_distance());
        // The player's teleport-in-progress flag holds the busy cursor up from the moment a
        // portal (or the log-in, or a log-off's fade) starts until the world has faded back in.
        let teleporting = self.teleport.anim.teleport_in_progress;
        if teleporting != was_teleporting {
            let busy = &mut self.objects.world.magic.busy_count;
            *busy = if teleporting {
                busy.saturating_add(1)
            } else {
                busy.saturating_sub(1)
            };
        }
        // A report line per state change: an animation that is *absent* on a live run must be
        // visible in the log, and a run that plays it must be able to say so.
        let after = self.teleport.anim.state;
        if after != before.1 {
            tracing::debug!(
                "portal-tunnel animation {:?} -> {after:?} at t={now:.2} \
                 (world {}, vdist {:?}, tunnel #{})",
                before.1,
                if self.teleport.world_hidden() {
                    "hidden"
                } else {
                    "drawn"
                },
                self.teleport.view_distance(),
                self.teleport.tunnels_played,
            );
        }
        let _ = before.0;
        // The rotation block's
        // notice send -- one fixed
        // built-in literal ( `L"In Portal Space - Please Wait..."`) on the tunnel's
        // entry frame and on every re-aim — lands on the client scroll handler,
        // which adds `(text, 0x1A, true, 0)`, drained by the
        // HUD at the top of the next frame into the spew panel (type `0x1A`'s only default
        // destination). Without this the animation raises the effect and nothing takes it.
        for (channel, text) in self.teleport.take_notices() {
            self.objects
                .world
                .scroll
                .on_display_string_info(channel, &text);
        }
        // World drawing reads `hidden`; the normal world render reads the override.
        // Credits has no backdrop element. Retail's black is the frame-begin clear:
        // the character-management screen builds the rotating preview, while the credits screen
        // only creates its two authored roots. Keep this first slice mode-specific so
        // the character-management presentation remains independent; entering Credits hides the
        // retained world immediately, and its existing action back to character management shows
        // that presentation again on the next frame.
        let credits = shell.hides_world();
        let hidden = self.teleport.world_hidden() || credits;
        self.present
            .set_world_view_state(hidden, self.teleport.view_distance());
        // The tunnel has been on the screen since the last frame when the last frame's step left
        // it in portal space too.
        let tunnel_shown = before.1.is_tunnel() && after.is_tunnel();
        if let Some(mut scene) = self.present.scene_mut(self.world.as_mut()) {
            scene.set_world_hidden(hidden);
            scene.set_tunnel_shown(tunnel_shown);
        }
        // The client sends the character login-complete notification, which is `0x00A1` on the Weenie queue.
        //
        // ACE uses it to run `Player.HandleLoginComplete`: measured on the live shard, a client
        // that never sends it is answered with `0xF659 Character_CharacterError(1)
        // ID_CHAR_ERROR_LOGON` a few seconds after entering the world. It belongs here because the
        // *animation* is what calls it -- once at the end of the world fade-in, and once in
        // the idle teleport-animation state for a teleport that played no animation.
        //
        // The client's own gate requires the player object to exist **and** every id in the two
        // content-profile lists to have a world object.
        // Only the first half is checked here; the contained-objects half needs a reachable answer
        // from the object tables and is not checked. Until it passes, the client's own
        // pending-login-complete retry is reproduced: the flag stays set and is tried again
        // next frame.
        if self.teleport.login_complete_owed() && self.objects.player().is_some() {
            if let Some(link) = self.link.as_mut() {
                match link
                    .net
                    .session
                    .send_action(&dereth_protocol::login::CharacterLoginCompleteNotification)
                {
                    Ok(stamp) => {
                        tracing::debug!("0x00A1 login complete (stamp {stamp})");
                        self.teleport.login_completes_sent += 1;
                        self.teleport.login_complete_sent();
                        // The server takes module saves from here on.
                        self.objects.world.player_system.login_complete_sent = true;
                    }
                    Err(e) => tracing::warn!("0x00A1 would not encode: {e}"),
                }
            } else {
                // No server to tell; do not spin on it every frame.
                self.teleport.login_complete_sent();
            }
        }
        let sounds = self.teleport.take_sounds();
        if !sounds.is_empty() {
            if let (Some(table), Some(audio)) = (self.ui_sound_table, self.audio.as_mut()) {
                for stype in sounds {
                    audio.play_ui_sound(dereth_audio::UiSoundRef::Table { table, stype });
                }
            }
        }
    }

    /// The teleport tunnel's swirl, stepped once a frame straight after the teleport tick.
    ///
    /// The tunnel is not just a hidden world: it is a preview space, built and driven from its UI
    /// update:
    ///
    /// * one object, the enum `0x10000001` setup -- `portalspace_background`;
    /// * one `DISTANT_LIGHT` at intensity **2.0**, direction `(0.3, -1.9, 0.65)` -- **negative**
    ///   y, where the 3D character preview's is positive;
    /// * the camera at `(0.24, -2.7, 0.88)`, re-issued every tunnel frame by the update;
    /// * the smart-box field of view, which makes the teleport's projection collapse apply to the
    ///   swirl as well as the world;
    /// * `set_sequence_animation(<DID for enum 0x10000002>, clear = 1, low = 1, **40.0** fps)`,
    ///   started when the portal-space element becomes visible, and cleared when the
    ///   tunnel ends;
    /// * a camera direction of `(0, current rotation angle, 0)` every frame, which is the eased
    ///   spin the teleport animation computes and exposes as `TeleportAnim::rotation_angle`.
    ///
    /// A 1.1 scale is **not** applied to the portal space: the client's 1.1 scale is set on the
    /// *world* camera, unconditionally.
    ///
    /// The sequence's real frame counter is what ends the tunnel ([`crate::teleport::Teleport`]),
    /// so the space is stepped whatever draws it; where it is drawn is the front end's
    /// ([`Shell::place_portal_space`]). A front end whose UI step needs this frame's tunnel state
    /// runs it at its own point, straight after [`Self::teleport_use_time`]; otherwise the runtime
    /// runs it at the foot of the UI step. See [`FrameDuties`].
    pub fn portal_space_use_time(&mut self, shell: &mut S) {
        use dereth_client_contract::overlay::{PreviewLight, PreviewSpace};
        use dereth_client_contract::teleport::{portal_space as ps, timing};

        self.duties.portal_driven = true;
        let now = self.timer.cur_time;
        // Elapsed seconds, on the same terms as the char-gen space's: nothing accumulated.
        let dt = (now - self.duties.portal_last_time).clamp(0.0, 0.25);
        self.duties.portal_last_time = now;
        let id = PreviewSpace::Portal;
        let tunnel = self.teleport.anim.state.is_tunnel();
        if !tunnel {
            // The tunnel fade-out's end: clear the teleport object's sequence anims and hide.
            if self.present.preview_has_anims(id, 0) {
                self.present.preview_clear_sequence_anims(id, 0);
            }
            self.teleport.portal_anim_frame = None;
            return;
        }

        let assets = std::sync::Arc::clone(&self.anim_assets);
        let store = std::sync::Arc::clone(&self.store);
        if self.present.preview_ensure(id, &assets) {
            // Start the portal-space animation once, on the transition to visible.
            let obj = crate::assets::enum_did(&*store, ps::UIASSET_GROUP, ps::OBJECT_ENUM);
            match obj {
                Some(o) => match self.present.preview_add_object(id, &store, o) {
                    Ok(Some(_)) => {}
                    Ok(None) => tracing::warn!("the portal object {o:?} would not load"),
                    Err(e) => tracing::warn!("the portal space failed: {e}"),
                },
                None => tracing::warn!("UIASSET portalspace_background does not resolve"),
            }
            self.present.preview_set_light(
                id,
                PreviewLight::Directional,
                ps::LIGHT_INTENSITY,
                dereth_primitives::Vec3::new(
                    ps::LIGHT_DIRECTION.0,
                    ps::LIGHT_DIRECTION.1,
                    ps::LIGHT_DIRECTION.2,
                ),
            );
            self.present.preview_use_world_fov(id);
        }

        // The update's portal-space-not-visible arm: start the sequence, place the camera,
        // show the space and hide the world. The teleport animation has already hidden the world.
        let anim = crate::assets::enum_did(&*store, ps::UIASSET_GROUP, ps::ANIMATION_ENUM);
        let angle = self.teleport.anim.rotation_angle;
        if !self.present.preview_has_anims(id, 0) {
            if let Some(a) = anim {
                #[allow(clippy::cast_possible_truncation)]
                // LINT-OK: `set_sequence_animation`'s framerate argument is a `float` literal
                // in the client -- 40.0.
                let fps = timing::PORTAL_FRAMERATE as f32;
                if !self
                    .present
                    .preview_set_sequence_animation(id, 0, a, true, 1, fps)
                {
                    // Said once: a presentation with no preview (the headless world) answers so
                    // every frame of portal space.
                    static SAID: std::sync::atomic::AtomicBool =
                        std::sync::atomic::AtomicBool::new(false);
                    if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                        tracing::warn!("portalspace_animation {a:?} is not in the dat");
                    }
                }
            }
        }
        self.present.preview_set_camera_position(
            id,
            dereth_primitives::Vec3::new(
                ps::CAMERA_POSITION.0,
                ps::CAMERA_POSITION.1,
                ps::CAMERA_POSITION.2,
            ),
        );
        #[allow(clippy::cast_possible_truncation)]
        // LINT-OK: the client's current rotation angle is a `double`, while the preview camera direction
        // is a `Vec3` of `float`s; the client narrows it here too.
        self.present.preview_set_camera_direction_degrees(
            id,
            dereth_primitives::Vec3::new(0.0, angle as f32, 0.0),
        );
        self.present.preview_use_time(id, dt);
        // The sequence's real frame counter.
        self.teleport.portal_anim_frame = self.present.preview_curr_frame_number(id, 0);
        // Where it draws is the front end's.
        shell.place_portal_space(&mut *self.present);
    }

    /// Move the player's own body to where the server has just put him.
    ///
    /// [`complete_player_teleport_at`] includes the accepted-edge relocation, teleport_hook and
    /// player-teleported command tail. The free seam lets tests drive the same path over a real
    /// body and inspect outgoing movement without a live connection.
    pub(super) fn player_teleport_use_time(&mut self, shell: &mut S) {
        // Before every early return: this counts the **call**, not the teleport, which is the only
        // thing that can tell a frame that skipped this step from a frame with nothing to do. The
        // pattern is the same as `position_use_times`: a step nothing drives is invisible to every
        // anchor in this project, and a mutation that deletes this call from `App::frame` survives
        // everything but this counter.
        //
        // Accepted local movement and its control/teleport callbacks complete before another
        // queued message is admitted, so this also runs at each delivery boundary inside
        // `deliver_session_events` — the analogue of the smart box's event dispatch handling
        // a received position once per admitted blob. The per-frame call is
        // `step_incoming_world_objects`'s, and it is unconditional; see the note there.
        self.events.push(FrameEvent::PlayerTeleportUseTime);
        if self
            .world
            .as_ref()
            .and_then(|w| w.character.as_ref())
            .is_none()
        {
            // No local body can execute the tail. Preserve the latest viewer/initial-placement
            // snapshots, but never retain a journal that a later body would replay out of time.
            let discarded = self.objects.discard_bodyless_player_dispatches();
            if discarded > 0 {
                self.events.push(FrameEvent::PlayerTeleportBeforeABody {
                    count: discarded,
                    reason: NoBodyReason::JournalDiscarded,
                });
            }
            return;
        }
        if self.objects.has_player_motion_dispatches() {
            // The packet stage has already accepted this batch's creates. Materialize their
            // existing shared scene prefix before calling the movement manager: a later setup
            // rebuild would otherwise erase the command, and a newly created target would be
            // mistaken for the missing-object MoveToPosition fallback. This is the pre-existing
            // create-before-movement batch contract, not a journal of all WorldObjects object edges.
            let store = std::sync::Arc::clone(&self.store);
            if let Err(e) =
                self.present
                    .prepare_object_dispatch(&store, &mut self.objects, self.world.as_mut())
            {
                tracing::warn!("player dispatch preparation failed: {e}");
                return;
            }
            if let Some(mut world) = self.present.scene_mut(self.world.as_mut()) {
                if let Some(c) = world.world_mut().character.as_mut() {
                    // As in ordinary object sync, claim the local id before adding remote
                    // bodies. No physics clock advances here. A target's DAT dimensions must
                    // exist before MoveToObject captures them, not after its first request.
                    c.adopt_server_id(self.objects.player());
                    self.objects.sync_physics_at(
                        &store,
                        &mut c.world,
                        dereth_primitives::LocalTime(self.timer.cur_time),
                    );
                }
                world.world_mut().refresh_object_geometry(&self.objects);
            }
        }
        // Movement-event and received-position handlers
        // execute these calls in message order. Independent pending snapshots would invert a
        // `0xF74C` followed by a teleport: the approach would be installed after teleport_hook
        // canceled it.
        for event in self.objects.take_player_motion_dispatches() {
            use crate::objects::PlayerMotionDispatch;
            let Some(mut world) = self.present.scene_mut(self.world.as_mut()) else {
                // The destination remains on Presence for initial scene placement. No body's
                // motion/teleport callback exists yet, so neither can be replayed on a new body.
                if matches!(event, PlayerMotionDispatch::Teleport { .. }) {
                    self.events.push(FrameEvent::PlayerTeleportBeforeABody {
                        count: 1,
                        reason: NoBodyReason::NoScene,
                    });
                }
                continue;
            };
            // Whether this teleport released the landscape, which hides the world below.
            let mut released = false;
            match event {
                PlayerMotionDispatch::Movement(buf) => {
                    if world.character().is_some() {
                        world
                            .world_mut()
                            .dispatch_player_movement(&buf, &self.objects);
                        if world.world_mut().take_player_movement_applied() {
                            // set_object_movement's accepted-player return is acted on immediately,
                            // not after a later player-teleported reapplication in this batch.
                            self.movement.lose_control_to_server_with_finish(
                                &mut self.char_input,
                                || {
                                    crate::jump::finish(
                                        &mut self.objects.world.combat,
                                        world.character(),
                                    )
                                },
                            );
                            self.events.push(FrameEvent::ServerControlLost(
                                ControlLossSite::MovementDispatch,
                            ));
                        }
                    }
                }
                PlayerMotionDispatch::Teleport {
                    position: pos,
                    timestamps,
                } => {
                    let numbering = self.objects.command_numbering();
                    let Some(character) = world.world_mut().character.as_mut() else {
                        self.events.push(FrameEvent::PlayerTeleportBeforeABody {
                            count: 1,
                            reason: NoBodyReason::NoCharacter,
                        });
                        continue;
                    };
                    let previous_cell = character.position().cell;
                    let had_previous_cell = character
                        .world
                        .get(character.handle)
                        .and_then(|body| body.cell)
                        .is_some();
                    complete_player_teleport_at(
                        pos,
                        character,
                        &mut self.movement,
                        &mut self.char_input,
                        |character| {
                            if let Some(link) = self.link.as_mut() {
                                self.position.send_movement_event(
                                    self.timer.cur_time,
                                    &body_motion_in(character, timestamps, numbering),
                                    &mut link.net.session,
                                );
                            }
                        },
                    );
                    // The body is held at its destination from here.
                    character.world.constrain_to(character.handle, &pos);
                    self.events.push(FrameEvent::PlayerTeleportApplied);
                    // A body waiting out of the world for its block's statics is lost there, as a
                    // body whose destination is not loaded is: it enters when the block is whole.
                    let waiting = character
                        .world
                        .get(character.handle)
                        .filter(|body| body.cell.is_none())
                        .map(|body| body.position.cell);
                    if let Some(cell) = waiting {
                        self.objects.player_waits_for_cells(
                            cell,
                            dereth_primitives::LocalTime(self.timer.cur_time),
                        );
                    }
                    if !had_previous_cell || pos.cell != previous_cell {
                        // Cell-release processing sees the body after the simple position set has
                        // committed the destination. Publish that live membership before the
                        // queued landscape release asks ObjectStream which cell the player left;
                        // the ordinary post-physics publication is later than this edge.
                        self.objects.publish_physics_cells(&mut character.world);
                        world.release_landscape_for_teleport(pos.cell.landblock());
                        // Nothing of the world is drawn from here until the teleport animation
                        // next decides whether it is hidden. The landscape has just been released
                        // and nothing at the destination is loaded on the frame the teleport
                        // lands, so there is nothing to draw the world from; that next tick starts
                        // the portal tunnel, and the destination is built behind it. Hidden now,
                        // the scene builds nothing at the destination on this frame: the player's
                        // own block waits for the tunnel to be on the screen, and is built first.
                        world.set_world_hidden(true);
                        released = true;
                        self.blocking_for_cells = true;
                    }
                    world.world_mut().follow_character_now();
                    tracing::info!(
                        "the server teleported the player to cell {:#010X} at ({:.2}, {:.2}, {:.2})",
                        pos.cell.0, pos.frame.origin.x, pos.frame.origin.y, pos.frame.origin.z,
                    );
                }
                PlayerMotionDispatch::Blip {
                    position: pos,
                    timestamps,
                } => {
                    let numbering = self.objects.command_numbering();
                    let Some(character) = world.world_mut().character.as_mut() else {
                        continue;
                    };
                    let previous_cell = character.position().cell;
                    let far = complete_player_blip_at(pos, character, |character| {
                        if let Some(link) = self.link.as_mut() {
                            self.position.send_position_event(
                                self.timer.cur_time,
                                &body_motion_in(character, timestamps, numbering),
                                &mut link.net.session,
                            );
                        }
                    });
                    if character.position().cell != previous_cell {
                        self.objects.publish_physics_cells(&mut character.world);
                    }
                    if far {
                        world.world_mut().follow_character_now();
                    }
                    tracing::debug!(
                        "the server put the player back at cell {:#010X} ({:.2}, {:.2}, {:.2})",
                        pos.cell.0,
                        pos.frame.origin.x,
                        pos.frame.origin.y,
                        pos.frame.origin.z,
                    );
                }
            }
            // The view holds the presentation and the world state; hand both back first.
            drop(world);
            if released {
                self.present
                    .set_world_view_state(true, self.teleport.view_distance());
            }
            self.deliver_jump_power_bar_notices(shell);
        }
        // The player's own positions that were not teleports, after every call this batch made,
        // so a teleport earlier in it is not undone.
        if let Some(pos) = self.objects.take_player_constraint() {
            if let Some(c) = self.world.as_mut().and_then(|w| w.character.as_mut()) {
                c.world.constrain_to(c.handle, &pos);
            }
        }
        for text in self.movement.take_notices() {
            self.objects
                .world
                .scroll
                .on_display_string_info(dereth_client_model::scroll::LOCAL_ERROR_TYPE, text);
        }
    }
}
