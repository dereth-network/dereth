//! Application construction and shell startup.

use super::*;

impl<S: Shell> App<S> {
    /// Run the twelve startup steps.
    ///
    /// The platform and the presentation are the caller's, and they are asked for at the steps
    /// the client builds them: `platform` at step 12, once the data files are open, and
    /// `present` straight after it, handed the window it just produced and its size -- the device
    /// is made for that window. A headless caller hands back what it already has.
    ///
    /// # Errors
    /// [`StartupError`] for any of the failures the client treats as fatal.
    pub fn bring_up(
        cfg: Config,
        platform: impl FnOnce(&Config) -> Result<Platform, StartupError>,
        present: impl FnOnce(
            &dyn WindowHost,
            u32,
            u32,
            &Config,
        ) -> Result<Box<S::Present>, StartupError>,
    ) -> Result<Self, StartupError> {
        Self::bring_up_with_store(cfg, None, platform, present)
    }

    /// [`Self::bring_up`] with the data files already open: step 10 takes `store` instead of
    /// opening [`Config::dat_dir`]. A platform with no file the client can open by path (a
    /// browser, which reads the player's files from its own storage) opens them itself. The
    /// world's overlay is laid over `store` as over the files a folder opens, and a later data
    /// patch reopens the overlay over the same `store`, so the patch is read there too.
    ///
    /// # Errors
    /// As [`Self::bring_up`].
    pub fn bring_up_with_store(
        cfg: Config,
        store: Option<std::sync::Arc<dereth_dat::RetailDatStore>>,
        platform: impl FnOnce(&Config) -> Result<Platform, StartupError>,
        present: impl FnOnce(
            &dyn WindowHost,
            u32,
            u32,
            &Config,
        ) -> Result<Box<S::Present>, StartupError>,
    ) -> Result<Self, StartupError> {
        // The client's initialization begins by forcing an 800x600 display size.
        //
        // Display preferences are loaded later in startup, after the force flag is already
        // set — so **the retail client opens its window at 800x600 whatever the profile names**,
        // and the saved resolution only reaches the presentation when gameplay-screen construction
        // lifts the force. Startup does not use the preference directly; it uses the preference
        // *through* that override.
        //
        // The one gate is this build's own. `Config::width`/`height` is also the headless render
        // extent, set directly by test files and capture runs, and a directly-set extent was never
        // display-preference load's answer. So the force only claims a presentation the preference
        // actually produced; see [`App::unforced_resolution`].
        let mut cfg = cfg;
        let unforced_resolution = (cfg.width, cfg.height);
        let forced_resolution = crate::config::FORCED_LOGIN_SIZE;
        let from_preference = cfg
            .load_display_preferences(None, true)
            .is_some_and(|p| (p.width, p.height) == unforced_resolution);
        if from_preference {
            cfg.width = forced_resolution.0;
            cfg.height = forced_resolution.1;
        }
        let forced_resolution = if from_preference {
            forced_resolution
        } else {
            unforced_resolution
        };
        let cfg = cfg;

        // Step 9: initialize networking, plus the connection portion of step 11.
        //
        // Network initialization allocates the client network object, the packet controller, and
        // five receive queues before the database opens because the dat cache uses queue 5. The
        // socket is bound later, when the run path connects before entering its frame loop.
        // Both are done here, because `App::new` is where this crate's fallible startup lives and
        // `App::run` returns a frame count rather than a `Result`: the command line is checked
        // first, and the connection is made once the data files are open and the world's overlay
        // is one the client takes. The observable difference is only *when* a bad `-h` is
        // reported, and it is still reported before any frame.
        //
        // A failure is fatal: startup returns the error and the process displays it before exit.
        //
        // **This is the normal path.** The shipped client connects unconditionally and
        // refuses to start without `-a` and `-h`, so it has no offline mode. This build does,
        // for the offline slices and the capture gate, and the way it keeps both is to make the
        // *credentials* the switch: given an account and a host, the client connects, exactly as
        // the launcher's child process does; given neither, it draws the world with no server.
        // `--no-connect` is the explicit opt-out, and giving one of the two without the other is
        // still the documented error rather than a silent offline start.
        if cfg.will_connect() {
            cfg.require_account_and_host().map_err(|e| {
                // The dialog shows corestrings 205 whatever went wrong and discards accumulated
                // connection text, so the detail goes to the log, which
                // is where this rebuild's equivalent of retail's full output text lives.
                tracing::error!("{}", e.detail);
                StartupError::CommandLine(e.to_string())
            })?;
        }

        // Step 10: open the data files. Files the platform opened carry the world's overlay as
        // files opened from a folder do; they are kept as the base a reopen lays it over again.
        let (store, base_store, refused) = match store {
            Some(base) => {
                let (laid, refused) = crate::world_overlay::lay_over_noting((*base).clone(), &cfg);
                let store = if laid.has_overlay() {
                    std::sync::Arc::new(laid)
                } else {
                    std::sync::Arc::clone(&base)
                };
                (store, Some(base), refused)
            }
            None => {
                let (store, refused) = crate::assets::open_store_noting(&cfg)?;
                (std::sync::Arc::new(store), None, refused)
            }
        };

        // Step 9's connection, once the world's overlay is known to be one the client takes: a
        // world whose overlay it refuses at the start is never connected to, and the reason is
        // the session's end (client divergence CD-031).
        let link = if cfg.will_connect() && refused.is_none() {
            // The connection sequence number is the low 32 bits of the current real-time
            // millisecond count. ACE reads it as `Timestamp` and otherwise ignores it.
            #[allow(clippy::cast_possible_truncation)]
            // LINT-OK: the deliberate 32-bit wrap of a millisecond counter, not a float conversion.
            let seq = (crate::platform::clock::system_unix_time().map_or(0, |d| d.as_millis())
                & u128::from(u32::MAX)) as u32;
            let client_port = u16::try_from(cfg.client_port).unwrap_or(0);
            let mut link = NetLink::connect(
                &cfg.host,
                u16::try_from(cfg.port).unwrap_or(0),
                client_port,
                &cfg.account,
                &cfg.vg_password,
                seq,
            )?;
            // Before the first login request goes: a world whose server wants another logon
            // version is sent that one.
            link.net.set_logon_version(&cfg.logon_version);
            Some(link)
        } else {
            None
        };
        // A headless client with no server answers for the server: see `crate::server_stub`.
        let server_stub = (link.is_none() && cfg.headless && refused.is_none())
            .then(crate::server_stub::ServerStub::default);

        // Step 12: UI initialization -> (windowed, title, 800, 600, visible, "").
        // The window and its metrics; `Platform` is supplied by a headless caller
        // and built here otherwise. Window creation lives in
        // [`crate::platform::window::open_window`].
        // The three platform seams, taken here because this is step 12 --
        // and the clock's epoch begins here rather than at an earlier startup step.
        // `Platform::open` opens the window first and takes the clock after it.
        let Platform {
            window,
            clock,
            pacer,
            dialog,
        } = platform(&cfg)?;
        // The size the window last closed at is where the force lifts to, for a window the player
        // sizes (client divergence CD-resizable-window), or else the saved resolution; either is
        // cut to the screen the window opens on.
        let unforced_resolution = if from_preference && window.player_sizes_window() {
            crate::config::fit_window_size(
                cfg.display.window_size.unwrap_or(unforced_resolution),
                window.largest_client_size(),
            )
        } else {
            unforced_resolution
        };
        let (client_w, client_h) = window.client_size();
        // A headless run has no window, so the rectangle it would have had is
        // seeded from the normal creation placement over the headless screen. That is
        // the *retail* placement — the screen centre — and it is deliberately not the divergence:
        // the divergence is about not moving a window that already exists, and a window being
        // created has no position to keep.
        // `false`, not `cfg.display.full_screen`: the window is created windowed whatever the
        // preference says, and full screen is applied once a screen that allows it is shown. See
        // [`Self::follow_gameplay_full_screen`] and `platform::window::open_window`.
        let frame_metrics = window.frame_metrics().unwrap_or((0, 0, 0));
        let window_rect = if window.has_window() {
            window.window_rect()
        } else {
            let seed = dereth_client_contract::window_proc::placement(
                false,
                true,
                i32::try_from(cfg.width).unwrap_or(i32::MAX),
                i32::try_from(cfg.height).unwrap_or(i32::MAX),
                &window.screen_metrics(frame_metrics),
            );
            Some(dereth_client_contract::window_proc::Rect {
                left: seed.x,
                top: seed.y,
                right: seed.x + seed.cx,
                bottom: seed.y + seed.cy,
            })
        };

        // Step 11 of graphics-engine startup, after which the client is ready.
        //
        // Only when the caller did not bring its own presentation. The device is
        // built here rather than by [`App::bring_up`] because it is made for the window the block
        // above has just produced, at that window's size.
        let mut present = present(&*window, client_w, client_h, &cfg)?;
        // The art packs, before any world is loaded, so the first one is drawn with them.
        if !cfg.art_packs.is_empty() {
            present.offer_art_packs(&cfg.art_packs);
        }
        // What the remaster's rows on the options pages answer to: whether NVIDIA's DLSS library
        // stands beside the client, and whether an art pack opened. Whether that pack is made for
        // the world's land is noted every frame (`App::note_art_pack_land`).
        #[cfg(feature = "fidelity")]
        dereth_client_contract::options::remaster::set_carried(
            dereth_client_contract::options::remaster::Carried {
                dlss: present.dlss_carried(),
                art_pack: present.art_pack_open(),
                art_pack_elsewhere: false,
            },
        );

        // The player's look file, beside the preferences.
        if !cfg.preferences_file.as_os_str().is_empty() {
            present.offer_look_file(&cfg.preferences_file.with_file_name("look.toml"));
        }

        let timer = Clock::init();

        let mut pump = Pump::new();
        pump.state.is_ready = true;
        // The full-screen preference, which is what Alt+Enter flips
        // (the event loop's epilogue) and what
        // render-preference polling compares against its shadow every frame.
        //
        // **It starts `false` regardless of the preference.** The preference
        // lives in `cfg.display.full_screen` and is what the options page writes;
        // it is applied once a screen that allows full screen is shown. Seeding the
        // shadow from the preference here would make the first frame full screen and then make
        // [`Self::follow_gameplay_full_screen`] undo it at a screen held at the login size, which
        // is a visible flash rather than a no-op. See that function for the whole rule.
        //
        // `allow_full_screen_mode` starts `false` for the same reason: no screen that allows it
        // is shown yet. [`Self::do_event_loop`] maintains it from the second line of every frame.
        pump.state.allow_full_screen_mode = false;
        // A headless run has no window to lose focus, so it is always the foreground application.
        // That matters: the frame pacer would otherwise cap every frame at 99 ms. A window has just
        // been created, which makes it the active one ([`Pump::on_window_created`]) until the
        // window system says it is not.
        pump.state.is_active_app = cfg.headless;
        pump.state.is_minimized = !cfg.headless;
        if !cfg.headless {
            pump.on_window_created(0);
        }

        // Read before the struct literal because `timer` is moved into it.
        let clock_start = timer.cur_time;
        // For the same reason: `cfg` is moved into it. `false` for the reason the
        // pump shadow above is.
        let started_full_screen = false;
        let started_sync_to_refresh = cfg.display.sync_to_refresh;

        // Built before the struct literal because `store` is moved into it.
        let anim_assets = std::sync::Arc::new(dereth_world_data::anim_assets::DatAnimAssets::new(
            std::sync::Arc::clone(&store),
        ));

        let objects = crate::objects::ObjectStream::with_store(std::sync::Arc::clone(&store));
        // Before the struct literal, for the same reason `anim_assets` is: `cfg`
        // is moved into it.
        // Every patch goes into the world's overlay, never into the locked files.
        let ddd = crate::world_overlay::patcher(&store, &cfg);
        let travel = crate::travel::Travel::new(crate::travel::StoreFiles::of(&cfg));
        // The object identity verdicts start now, whatever look is chosen, so a later switch to
        // the other era's look is instant. A presentation that draws no objects has no look to
        // switch, and nothing else reads them.
        let object_identity = present
            .draws_objects()
            .then(|| object_identity_for(&cfg, &store))
            .flatten();
        let explore = cfg.explore.then(crate::explore::Explore::default);
        let mut app = Self {
            cfg,
            state: AppState::Startup,
            pump,
            timer,
            clock,
            pacer,
            events: FrameEvents::new(),
            present,
            world: None,
            store,
            taboo_table: None,
            window,
            input: CameraInput::default(),
            char_input: crate::character::CharacterInput::default(),
            movement: crate::character::MovementCommands::default(),
            mouse_look: false,
            orbit: None,
            orbit_keys: crate::orbit::MovementKeys::default(),
            orbit_pending: Vec::new(),
            #[cfg(feature = "fidelity")]
            fidelity_told: Vec::new(),
            #[cfg(feature = "fidelity")]
            fidelity_held: Vec::new(),
            #[cfg(feature = "fidelity")]
            art_pack_land: None,
            orbit_look: (0.0, 0.0),
            smooth_animation: false,
            smooth_movement: false,
            press_attacks: false,
            interface_sets_view: false,
            last_mouse_move: 0.0,
            last_cursor: None,
            last_time: 0.0,
            last_target_tracking: None,
            last_option_environment: None,
            environment_override: crate::environment::EnvironmentOverrideState::default(),
            link,
            server_stub,
            script: EnterWorldScript::default(),
            nav_proof: None,
            travel,
            travel_status: crate::travel::TravelStatus::default(),
            map_places: None,
            map_places_read: None,
            map_places_of: (None, None),
            own_places_published: false,
            map_places_build: None,
            nav_spells: None,
            nav_academies: None,
            travel_fizzles: 0,
            travel_portal_refused: None,
            published: std::sync::Arc::default(),
            world_lists: super::world_lists::WorldLists::keeping(crate::travel::Kept::in_cache()),
            hinted: std::sync::Arc::default(),
            player_moves: 0,
            hook_player_moves: 0,
            travel_player_moves: 0,
            places_house_notices: 0,
            last_link_status: None,
            last_rejected: 0,
            last_net_error: None,
            dialog,
            connect_failure: None,
            device_lost: None,
            record_ended: None,
            objects,
            pending_scene: None,
            stance_kept: None,
            blocking_for_cells: false,
            world_watch: crate::world_watch::WorldWatch::default(),
            scene_config: None,
            backdrop: None,
            vista_seed: web_time::SystemTime::now()
                .duration_since(web_time::SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() ^ u64::from(d.subsec_nanos())),
            last_viewer_block: None,
            last_viewer_cell: None,
            last_object_report: None,
            viewer_block_gate: crate::report_gate::ReportGate::default(),
            object_report_gate: crate::report_gate::ReportGate::default(),
            unowned_gate: crate::report_gate::ReportGate::default(),
            unowned_suppressed: 0,
            scripted_preferences: Vec::new(),
            other_worlds_look: dereth_client_contract::options::other_worlds::Look::default(),
            scripted_actions: Vec::new(),
            frames_begun: 0,
            drew_last_frame: false,
            tick_pace: crate::platform::clock::TickPace::default(),
            perf: crate::perf::FramePerf::default(),
            perf_steps: [0.0; crate::frame::STEPS],
            perf_detail: crate::perf_capture::FrameDetail::default(),
            perf_font: false,
            detached: false,
            watching: false,
            titled: None,
            window_options: false,
            carried_world: None,
            window_has_no_extent: false,
            perf_capture: None,
            explore,
            build_commit: "unknown",
            playable_at: None,
            // The reporter seeds `last_sent_position_time` with the clock start, not zero.
            position: dereth_client_net::client_session::PositionReporter::new(clock_start),
            last_jump_request: None,
            interaction: crate::interaction::Interaction::new(),
            dialogs: crate::dialogs::DialogService::default(),
            resolution: crate::resolution::ResolutionTransaction::default(),
            actions: crate::actions::ActionQueue::default(),
            audio: None,
            host_state: HostState::default(),
            pending_ddd: Vec::new(),
            relay_patch_left: None,
            #[cfg(not(target_arch = "wasm32"))]
            bulk: None,
            bulk_feed: None,
            bulk_feeds: 0,
            bulk_asked: false,
            patch_share: crate::bulk_patch::FRAME_SHARE,
            patch_clock: crate::bulk_patch::WorkClock::default(),
            waiting_records: std::collections::VecDeque::new(),
            ddd,
            ddd_invalidation: None,
            store_generation: 0,
            base_store,
            pending_auto_layout: false,
            duties: FrameDuties::default(),
            interface_world: None,
            applied_full_screen: started_full_screen,
            applied_resolution: (client_w, client_h),
            applied_sync_to_refresh: started_sync_to_refresh,
            // True before a single preference has been read.
            use_forced_resolution: true,
            forced_resolution,
            login_step: 1,
            unforced_resolution,
            frame_metrics,
            window_rect,
            windowed_rect_before_full_screen: None,
            windowed_size: None,
            started_window_size: unforced_resolution,
            startup_sound_played: false,
            ui_sound_table: None,
            hud: S::Hud::default(),
            teleport: crate::teleport::Teleport::new(),
            anim_assets,
            frame_hook: None,
            world_players: None,
            hook_control_losses: 0,
            hook_chat: Vec::new(),
            hook_outcomes: Vec::new(),
            hook_messages: Vec::new(),
            hook_quit_pending: false,
            object_identity,
        };
        // A world overlay refused at the start ends the session before it began: the interface
        // shows why, as for any session's end, and its way out is the only one.
        if let Some(refusal) = refused {
            app.end_session_refused(&refusal);
        }
        Ok(app)
    }

    /// The asset seam, which is all any other consumer ever needs.
    #[must_use]
    pub fn assets(&self) -> &dyn dereth_primitives::AssetSource {
        &*self.store
    }

    /// Load the static scene — one landblock's terrain and scenery, plus the LOD window
    /// around it — and point the free camera at it.
    ///
    /// # Errors
    /// [`StartupError::Device`] when the region, the landblock or a device resource is unavailable.
    pub fn load_static_scene(
        &mut self,
        cfg: crate::scene::SceneConfig,
    ) -> Result<(), StartupError> {
        // The switches this scene was built from are kept so the world can be
        // built a *second* time; see [`App::scene_config`].
        self.scene_config = Some(cfg);
        self.present
            .load_world(&self.store, cfg, &mut self.world)
            .map_err(|e| StartupError::Device {
                cause: format!("{e}"),
            })?;
        if let Some(mut world) = self.present.scene_mut(self.world.as_mut()) {
            world.set_environment_override_state(self.environment_override.clone());
        }
        // `--explore`'s camera starts where its location says.
        if let (Some(start), Some(ws)) = (self.cfg.explore_start, self.world.as_mut()) {
            if let Some(block) = ws.viewer_block() {
                ws.camera = start.to_render(block);
            }
            // A location in a room stands the camera in it, drawn from inside.
            if let Some(cell) = crate::explore::room(&start) {
                use dereth_assets::Decode as _;
                let id = dereth_primitives::DataId(cell.0);
                let seen_outside = self
                    .store
                    .read_typed(dereth_dat::DbType::Cell, id)
                    .ok()
                    .and_then(|b| {
                        dereth_assets::world::EnvCell::decode_payload_in(
                            self.store.era_of(id),
                            id,
                            &b,
                        )
                        .ok()
                    })
                    .is_some_and(|c| c.flags & 1 != 0);
                ws.free_camera_cell = Some((cell, seen_outside));
            }
        }
        Ok(())
    }

    /// The look verdicts for a presentation that draws objects, `None` for one that doesn't.
    pub(super) fn start_object_identity(&self) -> Option<ObjectIdentityPrep> {
        self.present
            .draws_objects()
            .then(|| object_identity_for(&self.cfg, &self.store))
            .flatten()
    }

    /// Open the sound, with the interface's own sound table in it.
    pub(super) fn start_sound(&mut self) {
        // A headless run never takes the machine's audio endpoint, nor does a session without a
        // window.
        let want_device = self.cfg.sound && !self.cfg.headless && !self.detached;
        // Seed the random stream from `time(NULL)`. Called once immediately after timer
        // initialization and unconditionally, i.e.
        // **not** gated on DirectSound the way the CRT `srand` is.
        //
        // **A headless run seeds it with 1 instead**, for the same reason `Clock::fixed_step`
        // exists and by the same rule: `--headless` is a regression harness and its output must be
        // reproducible. The seed decides which row of a multi-row sound table
        // entry plays and *when* each ambient fires, so
        // with the wall clock in it two runs of the same frame report a different number of live
        // voices — which is what the headless acceptance gate compares. The windowed path reads the
        // clock, exactly as the client does; nothing but the headless harness is affected, and the
        // draw order within a seed is unchanged.
        let seed = if self.cfg.headless {
            1
        } else {
            crate::audio::ran2_seed(&*self.clock)
        };
        // The eight `Sound.*` preferences the `UserPreferences.ini` carries, rather than
        // `Prefs::default()`. The shipped client loads user preferences before the sound
        // manager registers anything, so file values are already present when sound starts.
        let sound_prefs = crate::audio::prefs_from_file(&self.cfg.preferences_file);
        let mut audio = crate::audio::Audio::new(sound_prefs, seed, want_device);
        // **The wizard's opening roll comes out of these two seeds.**
        // Character randomization draws the heritage and gender from `ran2`, the same stream
        // sound uses, and everything else from CRT `rand()`. The CRT stream
        // is seeded here or not at all -- sound initialization calls `srand`
        // only when DirectSound came up. A headless, silent run is therefore (1, 1) and its roll
        // is reproducible.
        self.host_state.chargen_seeds = Some((seed, audio.crt_seed()));
        if audio.has_device() {
            tracing::info!("audio device at {} Hz", audio.device_rate());
        } else {
            // Nothing hears this client, now or later: it holds no waves, before the first table
            // is read.
            audio = audio.without_waves();
        }
        // The one sound that proves the path: the UI button-press sound (0x72) out of the UI sound
        // table resolves, through entry 7
        // (play a sound-table row from the centre).
        if let Some(table) = crate::assets::enum_did(
            &*self.store,
            crate::audio::UI_SOUND_TABLE_GROUP,
            crate::audio::UI_SOUND_TABLE_ENUM,
        ) {
            if audio.load_sound_table(&self.store, table) {
                // Loading a table creates every non-zero sound referenced by its recursively
                // unpacked nodes. The UI table is not merely the
                // button-click row: the same resident object supplies portal and Admin_Environs
                // sounds. Loading only the click row would make those other producers reach a
                // valid table selection and then mix silence because their waves do not exist.
                audio.create_table_waves(&self.store, table);
                self.ui_sound_table = Some(table);
            }
        }
        self.audio = Some(audio);
    }

    /// Start input, sound, and the UI shell in the client's order.
    ///
    /// Split out of [`App::bring_up`] because only the first is fatal and because the two offline
    /// slices and the headless capture gate must keep running with none of them.
    /// Startup order is *data files* → *network* → *keymap* → *UI*, and sound comes up after
    /// the dat cache; the keymap is loaded before the UI
    /// because a text element registers input maps as soon as a screen builds one.
    ///
    /// # Errors
    /// [`StartupError::Device`] when the UI's own two dat objects are missing; without them no
    /// screen can be reached.
    pub fn start_shell(&mut self, shell: &mut S) -> Result<(), StartupError> {
        // The front end's device input first: a client with no key bindings is useless but can
        // still draw, so a front end that cannot load its bindings says so and carries on.
        shell.start_input(&mut UiContext::new(self));

        self.start_sound();

        // Initialize the UI after input and sound.
        if self.cfg.ui {
            // A session started with nothing to draw it brings its interface up with its window.
            if !self.detached {
                shell.start_ui(&mut UiContext::new(self))?;
            }
            // The preference store, if the front end did not start it at its own point.
            if !self.duties.preferences_started {
                dereth_client_contract::options::store::init();
                self.start_preferences();
            }
        }
        // `Attribute2ndTable 0x0E000003`, which the vitals bar needs
        // for every maximum it shows.
        // The server's era, when the launcher passed it, wins over the one the data files suggest.
        if let Some(era) = self.cfg.era {
            self.hud.era.era = era;
            self.hud.era.era_announced = true;
        }
        // And so do the systems it announces for its world, each over the era's table.
        self.hud.era.announced_features = self.cfg.era_features;
        // And the heritages it lets a new character be, when it says them.
        self.hud
            .era
            .announced_heritages
            .clone_from(&self.cfg.heritages);
        // And the rules the world's own client played by, which every front end and the object
        // model read from here.
        if let Some(name) = &self.cfg.world_rules.profile {
            tracing::info!(
                "playing by the world profile {name}: burden Strength {:+}, run scale {}, jump \
                 scale {}",
                self.cfg.world_rules.burden_strength_bonus,
                self.cfg.world_rules.run_scale,
                self.cfg.world_rules.jump_scale
            );
        }
        self.hud.era.world_rules = self.cfg.world_rules.clone();
        self.objects.world.world_rules = self.cfg.world_rules.clone();
        self.host_state.world_rules = self.cfg.world_rules.clone();
        self.hud.load_tables(&self.store, &self.objects.world);
        self.hud.install_tables(&mut self.objects.world);
        // The enum lookup `(0x11, 2, 0x14)` resolves to the shipped TabooTable `0x0E00001E`.
        // Load it once beside the other UI-owned tables; the option itself is synchronized at the
        // head of every HUD event batch because a world reset replaces `Scroll`.
        self.taboo_table = read_taboo_table(&self.store);
        // The enum lookup `(7, 2, 0x11)` selects the `ChatPoseTable`, registered by
        // the client and fetched as chat-pose lookup's first act. Loaded once, beside the
        // HUD's own tables, because `Interaction` has no dat store: it is the table that turns
        // `*wave*` into a motion, a `0x01E1` and a local echo, and the pose lookup's
        // `if (!table) return false` is exactly what a miss here reproduces.
        if self.interaction.chat_pose_table.is_none() {
            self.interaction.chat_pose_table = read_chat_pose_table(&self.store);
        }
        Ok(())
    }

    /// Start the preference store the options pages read, over a registry that holds its
    /// registered defaults: the display modes the adapter offers, and then the player's saved
    /// `UserPreferences.ini` over the defaults.
    ///
    /// A front end that rebuilds the registry itself runs this straight after; otherwise
    /// [`Self::start_shell`] registers the defaults and runs it once the UI is up. The display
    /// choices go before the file because a saved resolution resolves through their label list.
    ///
    /// A player whose file names no interface (a new player, or one whose file came from the
    /// original game) starts in the configuration's new-player interface, when it names one.
    pub fn start_preferences(&mut self) {
        use dereth_client_contract::options::{interface, store};
        self.duties.preferences_started = true;
        self.window_options = self.window.has_window();
        self.register_display_modes();
        // A window that goes by its screen's own pixels offers the interface scale, which the
        // profile keeps.
        if self.window.scales_interface() {
            dereth_client_contract::options::interface_scale::register();
        }
        // A window that draws full screen at a share of its screen's pixels offers the render
        // scale, at the share it starts at. Where the profile keeps it, it is registered before
        // the profile is read, and otherwise after, so the file cannot change it.
        let render_scale = self.window.render_scale();
        let in_profile = self.window.profile_keeps_render_scale();
        if let (Some(start), true) = (render_scale, in_profile) {
            dereth_client_contract::options::render_scale::register_in_profile(start);
        }
        let ini = crate::platform::files::read_to_string(&self.cfg.preferences_file)
            .ok()
            .and_then(|t| {
                dereth_client_contract::persist::preferences::UserPreferences::parse(&t).ok()
            });
        match &ini {
            Some(ini) => {
                let (applied, ignored) = store::load(ini);
                tracing::debug!("user preferences: {applied} applied, {ignored} for other owners");
            }
            // "A missing file is not an error": retail ignores the preference loader's result,
            // and the registered defaults are then what the page shows.
            None => tracing::info!("no UserPreferences.ini; registered defaults stand"),
        }
        if let (Some(start), false) = (render_scale, in_profile) {
            dereth_client_contract::options::render_scale::register(start);
        }
        // What the profile holds is no change of the player's.
        self.other_worlds_look = dereth_client_contract::options::other_worlds::Look::chosen();
        let start = interface::world_start(
            ini.as_ref(),
            self.cfg.world_slug.as_deref(),
            self.cfg.interface,
            self.store.classic_files().is_some(),
        );
        if let Some(start) = start.interface {
            store::set_value(
                interface::INTERFACE,
                dereth_client_contract::PrefValue::Int(start.value()),
            );
        } else if let Some(first) = self.cfg.new_player_interface {
            if interface::start_new_player(ini.as_ref(), first) {
                tracing::info!(
                    "the preferences name no interface: starting in the {} interface",
                    first.label()
                );
            }
        }
        // What the options hold now is where the run starts, a world's own interface included; the
        // save writes what changes from here.
        store::note_read();
        let started = interface::Interface::chosen();
        if start.classic_missing {
            let notice = interface::classic_missing_notice(started);
            tracing::info!("{notice}");
            // A system line: the chat window keeps it, where the status line shows an error for
            // moments and may have another window over it.
            self.objects.world.scroll.add_text_to_scroll(
                &notice,
                dereth_client_model::chat::text_type::SYSTEM,
                true,
                0,
            );
        }
        self.interface_world = self
            .cfg
            .world_slug
            .as_deref()
            .map(|world| interface::WorldChoice::new(world, started));
    }

    /// Offer what a window brings, as [`Self::start_preferences`] does, for a session that began
    /// without one: its screen's display modes, at the player's saved choice, and the interface
    /// scale only where the window takes it. A window the player sizes brings the size the last one
    /// closed at too, as [`Self::bring_up`] has it.
    pub(super) fn offer_window_options(&mut self) {
        use dereth_client_contract::options::{interface_scale, store};
        if std::mem::replace(&mut self.window_options, true) {
            return;
        }
        self.register_display_modes();
        if !self.window.scales_interface() {
            store::unregister_preference(interface_scale::INTERFACE_SCALE);
        }
        let Some(mut ini) = crate::platform::files::read_to_string(&self.cfg.preferences_file)
            .ok()
            .and_then(|t| {
                dereth_client_contract::persist::preferences::UserPreferences::parse(&t).ok()
            })
        else {
            return;
        };
        let resolution = self.cfg.display.resolution;
        if self.window.player_sizes_window()
            && self.unforced_resolution == (resolution >> 16, resolution & 0xFFFF)
        {
            let saved = ini.get(crate::config::DISPLAY_WINDOW_SIZE);
            self.unforced_resolution = crate::config::fit_window_size(
                saved
                    .and_then(crate::config::window_size)
                    .unwrap_or(self.unforced_resolution),
                self.window.largest_client_size(),
            );
            self.started_window_size = self.unforced_resolution;
        }
        let brought = [store::DISPLAY_RESOLUTION, store::DISPLAY_REFRESH_RATE];
        ini.entries
            .retain(|(key, _)| brought.iter().any(|b| b.eq_ignore_ascii_case(key.trim())));
        // The shared ones: a character in the world may have its own.
        dereth_client_contract::options::character_settings::put_away_for(|| store::load(&ini));
    }

    /// The interface shown is now `shown`: kept for the world the launcher named once it is a
    /// switch the player made ([`dereth_client_contract::options::interface::WorldChoice`]).
    pub fn note_interface_shown(
        &mut self,
        shown: dereth_client_contract::options::interface::Interface,
    ) {
        if let Some(world) = self.interface_world.as_mut() {
            world.shown(shown);
        }
    }

    /// Play the one sound the bring-up proves the device with, once.
    ///
    /// The UI button-press sound (`0x72`) through entry 7, which is the path the UI
    /// `MediaPlayback`'s sound media descriptor takes for every button in the game.
    pub fn play_startup_sound(&mut self) {
        if self.startup_sound_played {
            return;
        }
        let Some(table) = self.ui_sound_table else {
            return;
        };
        let Some(audio) = self.audio.as_mut() else {
            return;
        };
        audio.play_ui_sound(dereth_audio::UiSoundRef::Table {
            table,
            stype: crate::audio::SOUND_UI_BUTTON_PRESS,
        });
        self.startup_sound_played = true;
    }
}

/// The words chat may not carry. A miss is reported, and nothing is filtered.
pub(super) fn read_taboo_table(
    store: &dereth_dat::RetailDatStore,
) -> Option<std::sync::Arc<dereth_assets::TabooTable>> {
    let id = DataId(0x0E00_001E);
    store
        .read(id)
        .map_err(|e| e.to_string())
        .and_then(|bytes| {
            <dereth_assets::TabooTable as dereth_assets::Decode>::decode_payload(id, &bytes)
                .map_err(|e| e.to_string())
        })
        .map(std::sync::Arc::new)
        .map_err(|e| tracing::warn!("TabooTable: {e}"))
        .ok()
}

/// The chat poses. A miss is reported, and no pose is played.
pub(super) fn read_chat_pose_table(
    store: &dereth_dat::RetailDatStore,
) -> Option<std::sync::Arc<dereth_assets::tables::ChatPoseTable>> {
    store
        .ids_of(dereth_dat::DbType::ChatPoseTable)
        .into_iter()
        .next()
        .ok_or_else(|| "client_portal.dat carries no ChatPoseTable".to_owned())
        .and_then(|id| {
            let bytes = store.read(id).map_err(|e| e.to_string())?;
            <dereth_assets::tables::ChatPoseTable as dereth_assets::Decode>::decode_payload(
                id, &bytes,
            )
            .map_err(|e| e.to_string())
        })
        .map(std::sync::Arc::new)
        .map_err(|e| tracing::warn!("ChatPoseTable: {e}"))
        .ok()
}

/// The object identity verdicts started for `store`, as the configuration asks.
fn object_identity_for(
    cfg: &Config,
    store: &std::sync::Arc<dereth_dat::RetailDatStore>,
) -> Option<ObjectIdentityPrep> {
    let scene = cfg.scene_config();
    scene
        .object_identity_budget
        .and_then(|budget| ObjectIdentityPrep::start(store, budget, scene.object_identity_cache))
}
