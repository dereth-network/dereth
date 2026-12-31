//! The graphics device with the drawn world and the preview spaces on it: the scene's half of
//! the client's renderer.
//!
//! Device creation and presentation follow the frame bracket: prepare the graphics device, start
//! the frame, and end it. `dereth_render::device` does the work. What draws while no world is
//! loaded is one retail surface stretched over the back buffer, the first pixel from real data.
//! The UI that is drawn over the scene, and the preview spaces' placement in it, are the client
//! shell's (`dereth-client-shell`), whose renderer holds this one.
//!
//! **This module wires; it does not implement.** The texture decode below is
//! `dereth_assets::RenderSurface` + `dereth_render::texture::decode_surface`, and the quad geometry
//! and the half-pixel compensation are `dereth_render::ui`'s.

/// The retail surface the first-pixel quad draws, re-exported from
/// [`dereth_client_runtime::assets`] -- it is a dat id and nothing else.
pub use dereth_client_runtime::assets::FIRST_PIXEL_SURFACE;

/// Which preview space. There are only ever a handful and they are named rather than
/// allocated: `WorldView` has exactly one, and every char-gen page uses the same
/// shared character-preview viewport. The contract's, so any UI names the same four.
pub use dereth_client_contract::overlay::PreviewSpace as PreviewId;

#[cfg(gpu)]
pub use imp::*;

#[cfg(gpu)]
mod imp {
    use std::path::Path;

    use dereth_assets::{Decode, RenderSurface};
    use dereth_primitives::{AssetSource, DataId};
    use dereth_render::device::{
        DeviceConfig, Gpu, PerDrawConstants, PerFrameConstants, TextureSlot, WindowHandles,
    };
    use dereth_render::pixel_format::PixelFormatId;
    use dereth_render::pso::{PipelineKey, SurfaceContext};
    use dereth_render::surface::{surface_type as st, Surface};
    use dereth_render::texture::{decode_surface, SourcePixels};
    use dereth_render::vertex::VertexFormat;
    use dereth_render::{ui, DrawConstants, RenderError, ViewParams, ZFunc};

    use super::PreviewId;
    use dereth_client_contract::overlay::{
        OverlayDepth, OverlayItem, OverlayMaterial, OverlayReleased, OverlaySampler, OverlaySpace,
        OverlayTexture, OverlayVertex,
    };

    #[cfg(test)]
    use super::FIRST_PIXEL_SURFACE;

    /// The device, the first-pixel quad, the drawn world and the preview spaces.
    ///
    /// The quad is what draws while no world is loaded; [`SceneRenderer::load_world`] replaces it.
    /// The client shell's renderer holds this beside what the UI draws, so the renderer's slot in
    /// the documented frame order stays a single call.
    #[derive(Debug)]
    pub struct SceneRenderer {
        /// The device. Public so the renderer that holds this one can draw the UI on it while it
        /// reads the preview spaces.
        pub gpu: Gpu,
        /// How many times larger than its own size the interface is drawn
        /// ([`Self::set_interface_scale`]).
        interface_scale: u32,
        /// The part of the back buffer the host gives the frames ([`Self::set_inset`]).
        region: Option<dereth_primitives::Inset>,
        scene: Option<FullScreenQuad>,
        /// The scene's drawing half. Its world state is the application's, and
        /// every method here that reads the world is handed it.
        world: Option<crate::world_scene::SceneDraw>,
        /// Set while the teleport tunnel is up. [`SceneRenderer::draw_scene`] returns early
        /// while it is set.
        world_hidden: bool,
        /// Whether the window can be shown: false while it is minimized, when nothing is presented.
        window_shown: bool,
        /// A loaded world's upload arenas wait to be reserved: the reservation presents empty
        /// frames, so a world loaded while the window is minimized reserves them as the first
        /// frame after is begun.
        arena_wanted: bool,
        /// The override view distance, in force while the view-distance override is
        /// set — the teleport animation's projection collapse. Applied around the world draw
        /// rather than left set, because the client's own global is only ever read from inside a
        /// draw.
        pub view_distance: Option<f32>,
        /// The creature-mode preview spaces this process holds, keyed by
        /// [`PreviewId`]. They live for the life of the device rather than of a screen, because
        /// the geometry and the textures behind them are the expensive part and the char-gen
        /// wizard is entered and left repeatedly.
        // ORDER-OK: a lookup by a fixed key; the draw order is the client shell's.
        pub previews: std::collections::BTreeMap<PreviewId, crate::preview::PreviewSpace>,
        /// The game field of view, which a space carrying the smartbox-FOV flag divides by its own
        /// aspect. It comes from the `Render.FieldOfView`
        /// preference; the preference system is not wired, so this is its 90-degree default.
        pub world_fov: f32,
        /// The overlay's textures, by the key their front end chose. See [`Self::overlay_upload`].
        // ORDER-OK: a lookup by key; nothing iterates it in an order anyone sees.
        overlay_textures: std::collections::BTreeMap<OverlayTexture, TextureSlot>,
        /// The overlay's three pipeline states, image / invert / text, built on first use.
        overlay_pipelines: Option<[PipelineKey; 3]>,
        /// The picture a front end asked to lay on the ground, and the pipeline state it is drawn
        /// with, built on first use. See [`Self::set_ground_markers`].
        ground_markers: Vec<dereth_client_contract::overlay::GroundMarker>,
        /// The ground marks asked for (see [`Self::set_ground_marks`]).
        ground_marks: Vec<dereth_client_contract::overlay::GroundMark>,
        /// The bands asked for (see [`Self::set_world_bands`]).
        world_bands: Vec<dereth_client_contract::overlay::WorldBand>,
        marker_pipeline: Option<PipelineKey>,
        /// The object identity verdicts the application worked out for its store, once it has
        /// them ([`Self::offer_object_identity`]): every world loaded after draws the other era's
        /// look with them.
        object_identity:
            Option<std::sync::Arc<dereth_client_runtime::object_identity::ObjectIdentity>>,
        /// What models drawn as fixed objects wear ([`Self::dress_models`]).
        dressed: std::sync::Arc<crate::world_scene::DressedModels>,
        /// The art pack the application named ([`Self::offer_art_packs`]), once it is open: the
        /// remaster of the world loaded now and of every one after draws it as its switches say,
        /// on a land it is made for.
        #[cfg(feature = "remaster")]
        art_pack: Option<std::sync::Arc<crate::art_pack::ArtPack>>,
        /// The art packs the application named, those made for the world's land opened the first
        /// time the remaster is on.
        #[cfg(feature = "remaster")]
        art_pack_opening: crate::art_pack::PackOpening,
        /// The marks drawn in the world this frame, after it and against its depth. The front
        /// end replaces them every frame.
        pub world_marks: Vec<crate::marks::WorldMark>,
        /// The filled triangles drawn in the world this frame, after the marks and as they are.
        /// The front end replaces them every frame.
        pub world_fills: Vec<crate::marks::WorldFill>,
        /// One white texel, which the marks are drawn with.
        marks_white: Option<TextureSlot>,
        /// The player's look file the application named ([`Self::offer_look_file`]), read by
        /// the remaster of every world loaded from now on.
        #[cfg(feature = "remaster")]
        look_file: Option<std::path::PathBuf>,
        /// Whether the window is in the background, as the frame loop last said
        /// ([`Self::set_in_background`]).
        #[cfg(feature = "remaster")]
        background: bool,
    }

    /// A decoded retail surface and the six vertices that stretch it over the back buffer.
    #[derive(Debug)]
    struct FullScreenQuad {
        texture: TextureSlot,
        vertices: Vec<u8>,
        key: PipelineKey,
        alpha_ref: u8,
    }

    impl SceneRenderer {
        /// Construct the renderer and its graphics device.
        ///
        /// `window` is `None` to render to an offscreen texture, which makes a run possible
        /// without a display; such a device prefers the software rasterizer.
        ///
        /// The backend is the default (Vulkan; in a test build, the one the test-only
        /// `DERETH_TEST_RENDERER` names). [`Self::new_on`] is the form the client uses once it
        /// has read `--renderer` and the `Renderer=` preference.
        ///
        /// # Errors
        /// [`RenderError`] when the selected backend can create no device.
        pub fn new(
            window: Option<WindowHandles>,
            width: u32,
            height: u32,
        ) -> Result<Self, RenderError> {
            Self::from_device(Gpu::new(
                window,
                &Self::device_config(width, height, window.is_none()),
            )?)
        }

        /// The same, on a named backend. A backend this build does not have
        /// is an error, which is what lets the caller log its fallback line.
        ///
        /// # Errors
        /// [`RenderError`] when `backend` is not in this build, or can create no device.
        pub fn new_on(
            backend: dereth_render::device::Backend,
            window: Option<WindowHandles>,
            width: u32,
            height: u32,
        ) -> Result<Self, RenderError> {
            Self::from_device(Gpu::new_on(
                backend,
                window,
                &Self::device_config(width, height, window.is_none()),
            )?)
        }

        /// [`Self::new_on`], with the device asked for what the remaster draws with when
        /// `remaster` says so, in a build that has it, and on the software rasterizer only when
        /// `software` says so, with a window or without one.
        ///
        /// # Errors
        /// As [`Self::new_on`].
        pub fn new_on_for(
            backend: dereth_render::device::Backend,
            window: Option<WindowHandles>,
            width: u32,
            height: u32,
            remaster: bool,
            software: bool,
        ) -> Result<Self, RenderError> {
            #[cfg_attr(not(feature = "remaster"), allow(unused_mut))]
            let mut config = Self::device_config(width, height, software);
            #[cfg(feature = "remaster")]
            {
                config.remaster = remaster;
            }
            #[cfg(all(feature = "dlss", windows))]
            if remaster {
                config.remaster_extensions = crate::world_scene::remaster_device_extensions();
            }
            #[cfg(not(feature = "remaster"))]
            let _ = remaster;
            Self::from_device(Gpu::new_on(backend, window, &config)?)
        }

        /// Whether NVIDIA's DLSS library stands beside the client, so the remaster can load it.
        #[cfg(all(feature = "dlss", windows))]
        #[must_use]
        pub fn dlss_carried(&self) -> bool {
            crate::world_scene::remaster_dlss_carried()
        }

        /// Whether an art pack is open, or named and read as one to be opened when the remaster
        /// is first on: what the remaster's art pack box draws.
        #[cfg(feature = "remaster")]
        #[must_use]
        pub fn art_pack_open(&self) -> bool {
            self.art_pack.is_some() || self.art_pack_opening.named()
        }

        /// Whether an art pack named is made for `land`, so it draws on a world laid there: what
        /// the remaster's art pack box says it is not.
        #[cfg(feature = "remaster")]
        #[must_use]
        pub fn art_pack_made_for(&self, land: dereth_assets::art_pack::Land) -> bool {
            self.art_pack_opening.named_for(land)
        }

        /// How the frame is drawn, for `@report` and `@perfcapture`: the renderer and the
        /// adapter, the remaster and its options, the art pack,
        /// and where the frame is drawn from for the camera in `ws`.
        #[must_use]
        pub fn render_context(
            &self,
            ws: Option<&dereth_client_runtime::world_state::WorldState>,
        ) -> dereth_client_runtime::report::RenderContext {
            let gpu = &self.gpu;
            #[allow(unused_mut)]
            let mut r = dereth_client_runtime::report::RenderContext {
                renderer: gpu.backend().name().to_owned(),
                adapter: gpu.adapter_name().to_owned(),
                driver: gpu.adapter_driver(),
                present_mode: gpu.present_mode(),
                render_scale: 100,
                ..Default::default()
            };
            let _ = ws;
            #[cfg(feature = "remaster")]
            if let Some(world) = self.world.as_ref() {
                use dereth_client_runtime::render_prefs::FidelityFeature;
                let f = &world.cfg.render.fidelity;
                r.remaster = world.remaster_on();
                if r.remaster {
                    r.effects = FidelityFeature::ALL
                        .into_iter()
                        .filter(|&b| b != FidelityFeature::Remaster && f.value(b) != 0)
                        .map(|b| {
                            let name = b.name().trim_start_matches("Fidelity.");
                            format!("{name}={}", f.value(b))
                        })
                        .collect::<Vec<_>>()
                        .join(",");
                    let upscaled = f.value(FidelityFeature::RemasterUpscale) != 0
                        || f.value(FidelityFeature::RemasterDlss) != 0;
                    let scale = f.value(FidelityFeature::RemasterScale);
                    r.upscaler = crate::world_scene::remaster_upscaler_drawn().to_owned();
                    if upscaled {
                        r.render_scale = if scale == 0 {
                            dereth_client_contract::options::remaster::SCALE_DEFAULT
                        } else {
                            scale
                        };
                    }
                }
                let land = world.art_pack_land();
                if let Some(pack) = self.art_pack.as_ref().filter(|p| p.is_made_for(land)) {
                    r.art_pack = Some((pack.name.clone(), pack.hash.clone()));
                }
            }
            r
        }

        /// What the scene's and the remaster's parts of the last frame took and drew, for
        /// `@perfcapture`. `None` while no world is drawn.
        #[must_use]
        pub fn present_costs(&mut self) -> Option<dereth_client_runtime::report::PresentCosts> {
            let world = self.world.as_ref()?;
            let c = world.frame_costs();
            // The frame just ended carried the number before the device's count of frames.
            let device_frame = self.gpu.frame_stamp().saturating_sub(1);
            let world_undrawn =
                !dereth_client_runtime::report::world_drawn_in(c.frame, device_frame);
            #[cfg_attr(not(feature = "remaster"), allow(unused_mut))]
            let mut costs = dereth_client_runtime::report::PresentCosts {
                walk: c.walk,
                remaster: c.remaster,
                draws: c.draws,
                cells: c.cells,
                objects: c.objects,
                device_frame: Some(device_frame),
                world_undrawn,
                ..Default::default()
            };
            #[cfg(feature = "remaster")]
            if let Some(r) = world.remaster_frame_costs(&mut self.gpu) {
                if let Some((frame, passes)) = r.timed {
                    costs.gpu = passes;
                    costs.gpu_new = true;
                    costs.gpu_frame = frame;
                }
                costs.items = Some(r.items);
                costs.forward = Some(r.forward);
                costs.remaster_draws = Some(r.draws);
                costs.remaster_indirect = Some(r.indirect);
                costs.remaster_dispatches = Some(r.dispatches);
            }
            Some(costs)
        }

        /// The render device configuration as this client fills it, preferring the software
        /// rasterizer when `software` says so. The same for either backend.
        fn device_config(width: u32, height: u32, software: bool) -> DeviceConfig {
            DeviceConfig {
                width,
                height,
                force_software: software,
                ..DeviceConfig::default()
            }
        }

        /// The renderer over a device its caller opened, with the adapter and configuration the
        /// caller chose: a tool that draws off screen on the machine's own graphics card opens
        /// its device itself.
        ///
        /// # Errors
        /// None today; kept a `Result` so the caller's chain reads as the constructors' does.
        pub fn on_device(gpu: Gpu) -> Result<Self, RenderError> {
            Self::from_device(gpu)
        }

        fn from_device(gpu: Gpu) -> Result<Self, RenderError> {
            Ok(Self {
                gpu,
                interface_scale: 1,
                region: None,
                scene: None,
                world: None,
                world_hidden: false,
                window_shown: true,
                arena_wanted: false,
                view_distance: None,
                previews: std::collections::BTreeMap::new(),
                world_fov: dereth_render::camera::DEFAULT_FOV_DEGREES
                    * dereth_render::camera::DEG_TO_RAD,
                overlay_textures: std::collections::BTreeMap::new(),
                overlay_pipelines: None,
                ground_markers: Vec::new(),
                ground_marks: Vec::new(),
                world_bands: Vec::new(),
                marker_pipeline: None,
                object_identity: None,
                dressed: std::sync::Arc::default(),
                #[cfg(feature = "remaster")]
                art_pack: None,
                #[cfg(feature = "remaster")]
                art_pack_opening: crate::art_pack::PackOpening::default(),
                world_marks: Vec::new(),
                world_fills: Vec::new(),
                marks_white: None,
                #[cfg(feature = "remaster")]
                look_file: None,
                #[cfg(feature = "remaster")]
                background: false,
            })
        }

        /// Build the static scene, textures and all.
        ///
        /// Everything is created **before** the first frame, deliberately: `Gpu::upload_texture`
        /// resets and closes the frame command list, so a texture created between `begin_frame` and
        /// `end_frame` would discard the frame's recorded commands. That is also why the dynamic
        /// upload arena is reserved here rather than grown on demand — see
        /// [`crate::world_scene::SceneReads::upload_reservation`].
        ///
        /// # Errors
        /// [`dereth_world_data::landblock::WorldError`] when the region, the landblock or a device resource is
        /// unavailable.
        pub fn load_world(
            &mut self,
            store: &std::sync::Arc<dereth_dat::RetailDatStore>,
            cfg: dereth_client_runtime::scene::SceneConfig,
            world: &mut Option<dereth_client_runtime::world_state::WorldState>,
        ) -> Result<(), dereth_world_data::landblock::WorldError> {
            let (mut scene, mut ws) = crate::world_scene::SceneDraw::load_with_identity(
                store,
                &mut self.gpu,
                cfg,
                self.object_identity.clone(),
                std::sync::Arc::clone(&self.dressed),
            )?;
            #[cfg(feature = "remaster")]
            scene.set_remaster_look_file(self.look_file.clone());
            #[cfg(feature = "remaster")]
            {
                // Each picture names the folder of the pack it came from, if any. A pack made for
                // another land is left off this one; the packs made for it are opened when the
                // remaster is on.
                scene.set_remaster_pack(self.art_pack.clone(), None);
                let opening = &self.art_pack_opening;
                if opening.named() && !opening.named_for(scene.art_pack_land()) {
                    tracing::info!(
                        "the art pack is not drawn: it is not made for this world's land"
                    );
                }
            }
            if cfg.character {
                // The region is re-read rather than threaded through `load`: it is one
                // record, the data cache memoises it in the client, and keeping `load`'s signature is
                // worth more than the read. It is the world's own region.
                let region = crate::world_scene::world_region(store)?;
                scene.attach_character(&mut ws, store, &region, &mut self.gpu)?;
            }
            if self.window_shown {
                scene
                    .reserve_upload_arena(&mut self.gpu)
                    .map_err(|e| dereth_world_data::landblock::WorldError::Render(e.to_string()))?;
            }
            self.arena_wanted = !self.window_shown;
            self.scene = None;
            self.world = Some(scene);
            *world = Some(ws);
            Ok(())
        }

        /// Give the server's objects geometry and their new frames.
        ///
        /// Called once per frame, **outside** `begin_frame`/`end_frame`, for the same reason
        /// [`SceneRenderer::load_world`] is: creating a texture runs a command list of its own.
        ///
        /// # Errors
        /// [`dereth_world_data::landblock::WorldError`] when a device resource cannot be created.
        pub fn sync_objects(
            &mut self,
            store: &std::sync::Arc<dereth_dat::RetailDatStore>,
            stream: &mut dereth_client_runtime::objects::ObjectStream,
            ws: Option<&mut dereth_client_runtime::world_state::WorldState>,
        ) -> Result<(), dereth_world_data::landblock::WorldError> {
            let (Some(world), Some(ws)) = (self.world.as_mut(), ws) else {
                return Ok(());
            };
            world.sync_objects(ws, store, &mut self.gpu, stream)
        }

        /// Install the 3D viewport's rectangle on the scene, if there is one.
        ///
        /// The viewport handler uses the region's x, y, width, and height with depth disabled;
        /// this is the same call, deferred to the scene because in this build the viewport reaches
        /// the device inside [`crate::world_scene::SceneReads::draw`]'s own bracket rather than as
        /// standing device state.
        ///
        /// A no-op with no world loaded, which is the char-gen and intro case: those screens draw
        /// their own viewports through the client shell's preview queue.
        pub fn set_game_viewport(&mut self, viewport: Option<dereth_render::camera::Viewport>) {
            if let Some(world) = self.world.as_mut() {
                world.set_game_viewport(viewport);
            }
        }

        /// The rectangle the scene **actually draws into**, or `None` with no world loaded.
        ///
        /// `WorldScene::effective_viewport`, not the stored field: this answers the window for a
        /// build that took the rectangle and then did not use it.
        #[must_use]
        pub fn game_viewport(
            &self,
            ws: Option<&dereth_client_runtime::world_state::WorldState>,
        ) -> Option<dereth_render::camera::Viewport> {
            let (w, h) = self.size();
            let (world, ws) = (self.world.as_ref()?, ws?);
            Some(world.effective_viewport(ws, w, h))
        }

        /// Run the shared create/appearance prefix before App dispatches accepted player motion.
        /// This never consumes movement snapshots. Like full sync, it must be outside a frame.
        pub fn prepare_object_dispatch(
            &mut self,
            store: &std::sync::Arc<dereth_dat::RetailDatStore>,
            stream: &mut dereth_client_runtime::objects::ObjectStream,
            ws: Option<&mut dereth_client_runtime::world_state::WorldState>,
        ) -> Result<(), dereth_world_data::landblock::WorldError> {
            let (Some(world), Some(ws)) = (self.world.as_mut(), ws) else {
                return Ok(());
            };
            world.prepare_object_dispatch(ws, store, &mut self.gpu, stream)
        }

        /// Fetch and generate the landblocks the window scrolled onto.
        ///
        /// Called once per frame, **outside** `begin_frame`/`end_frame`, for the same reason
        /// [`SceneRenderer::sync_objects`] is. It is a no-op on every frame that did not cross a
        /// landblock boundary.
        ///
        /// # Errors
        /// [`dereth_world_data::landblock::WorldError`] when a device resource cannot be created.
        pub fn stream_world(
            &mut self,
            store: &dereth_dat::RetailDatStore,
            ws: Option<&mut dereth_client_runtime::world_state::WorldState>,
        ) -> Result<(), dereth_world_data::landblock::WorldError> {
            let (Some(world), Some(ws)) = (self.world.as_mut(), ws) else {
                return Ok(());
            };
            world.stream(ws, store, &mut self.gpu)
        }

        /// [`dereth_client_runtime::present::Presentation::make_object_chains`]: the mip chains
        /// `creates`' pictures will need, made together and kept.
        pub fn make_object_chains(
            &mut self,
            store: &std::sync::Arc<dereth_dat::RetailDatStore>,
            ws: Option<&mut dereth_client_runtime::world_state::WorldState>,
            creates: &[(dereth_primitives::DataId, &dereth_protocol::types::ObjDesc)],
        ) {
            let (Some(world), Some(ws)) = (self.world.as_mut(), ws) else {
                return;
            };
            let assets = dereth_client_runtime::world_objects::anim_assets(ws, store);
            world.make_object_chains(&assets, store, &self.gpu, creates);
        }

        /// The per-frame poll over the scene-owned `Render.*` preferences. A no-op on every frame on which none of them
        /// moved, which is every frame but the one after an options-page Apply.
        ///
        /// # Errors
        /// [`dereth_world_data::landblock::WorldError`] when the rebuild a changed preference asks for fails.
        pub fn update_render_preferences(
            &mut self,
            store: &dereth_dat::RetailDatStore,
            ws: Option<&mut dereth_client_runtime::world_state::WorldState>,
        ) -> Result<
            dereth_client_runtime::frame_events::RenderPrefWork,
            dereth_world_data::landblock::WorldError,
        > {
            let (Some(world), Some(ws)) = (self.world.as_mut(), ws) else {
                return Ok(dereth_client_runtime::frame_events::RenderPrefWork::default());
            };
            let work = world.update_from_preferences(ws, store, &mut self.gpu);
            #[cfg(feature = "remaster")]
            self.poll_art_pack();
            work
        }

        /// The art packs the application named: those made for the world's land opened, on a
        /// thread of their own, the first time the remaster is on, and handed to the world once
        /// they are, its remaster started again to draw them. A world on another land, which
        /// other packs are made for, has those opened in their place.
        #[cfg(feature = "remaster")]
        fn poll_art_pack(&mut self) {
            let Some(world) = self.world.as_mut() else {
                return;
            };
            if world.remaster_on() {
                self.art_pack_opening.want(world.art_pack_land());
            }
            let Some((opened, seconds)) = self.art_pack_opening.take() else {
                return;
            };
            match opened {
                Ok(pack) => {
                    for problem in &pack.problems {
                        tracing::warn!("art pack {:?}: {problem}", pack.name);
                    }
                    tracing::info!(
                        "art pack {:?}: {} models, {} triangles, {} pictures, opened in {:.2} s",
                        pack.name,
                        pack.models.len(),
                        pack.triangles(),
                        pack.images.len(),
                        seconds
                    );
                    let pack = std::sync::Arc::new(pack);
                    self.art_pack = Some(std::sync::Arc::clone(&pack));
                    world.offer_remaster_pack(pack, &mut self.gpu);
                }
                Err(e) => tracing::warn!("the art pack is not drawn: {e}"),
            }
        }

        /// The renderer's half of the smart-box reset on a second login.
        ///
        /// Retail's cell-manager reset: if a current cell is held, it releases that cell, clears
        /// the pointer, and flushes the interior cells. It releases the whole landscape when the
        /// load position is an outdoor cell or the held cell had been seen from outside. It then
        /// flushes the ambient sound tables.
        ///
        /// Here the landblock window, the resident blocks, the interior cells and the body are all
        /// [`crate::world_scene::WorldScene`], so the whole scene is what goes. **The textures are
        /// handed back first** through [`crate::world_scene::SceneWrites::release_textures`]: more than
        /// four scenes on one device exhaust the descriptor heap, so a second login that simply
        /// built a second scene would leak a whole world of descriptors.
        ///
        /// Returns the number of texture slots handed back, so a test can tell a teardown that ran
        /// from one that returned.
        pub fn release_world(
            &mut self,
            ws: &mut Option<dereth_client_runtime::world_state::WorldState>,
        ) -> u32 {
            let Some(mut world) = self.world.take() else {
                return 0;
            };
            *ws = None;
            world.release_textures(&mut self.gpu)
        }

        /// The scene, for the camera.
        pub fn world_mut(&mut self) -> Option<&mut crate::world_scene::SceneDraw> {
            self.world.as_mut()
        }

        /// The art packs at `paths`, each a folder or the file it was packed into, bottom first,
        /// as one stack for every world loaded from now on: a later pack's models, grounds,
        /// materials and lighting win over an earlier one's. Those made for the land of the world
        /// drawn are opened the first time the remaster is on, on a thread of their own, and drawn
        /// once they are: until then, and while the remaster is off, nothing of them is read but
        /// their manifests. A pack made for another land is not drawn on this one. A pack that
        /// will not open (a packed file that is damaged among them) is reported and left out, and
        /// with none the world is drawn without one; a model that will not read is reported and
        /// left out.
        #[cfg(feature = "remaster")]
        pub fn offer_art_packs(&mut self, paths: &[std::path::PathBuf]) {
            let from = paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            self.art_pack_opening = crate::art_pack::PackOpening::new(paths);
            if self.art_pack_opening.named() {
                tracing::info!("art pack {from}: opened when the remaster is on");
            } else {
                tracing::warn!("the art pack {from} is not drawn: no pack reads there");
            }
        }

        /// The player's look file: the remaster of the world loaded now and of every one after
        /// reads it while it is on, and again whenever what it holds changes.
        #[cfg(feature = "remaster")]
        pub fn offer_look_file(&mut self, file: &Path) {
            self.look_file = Some(file.to_path_buf());
            if let Some(world) = self.world.as_mut() {
                world.set_remaster_look_file(Some(file.to_path_buf()));
            }
        }

        /// The object identity verdicts the application worked out: kept for every world loaded
        /// from now on, and handed to the one loaded now.
        pub fn offer_object_identity(
            &mut self,
            identity: std::sync::Arc<dereth_client_runtime::object_identity::ObjectIdentity>,
        ) {
            if let Some(world) = self.world.as_mut() {
                world.offer_object_identity(std::sync::Arc::clone(&identity));
            }
            self.object_identity = Some(identity);
        }

        /// What models drawn as fixed objects wear: in every world loaded from now on, and in the
        /// blocks the one loaded now builds from now on.
        pub fn dress_models(&mut self, dressed: std::sync::Arc<crate::world_scene::DressedModels>) {
            if let Some(world) = self.world.as_mut() {
                world.dress_models(std::sync::Arc::clone(&dressed));
            }
            self.dressed = dressed;
        }

        /// Exchange the drawn world with another world built on this device.
        pub fn swap_world(&mut self, other: &mut Option<crate::world_scene::SceneDraw>) {
            std::mem::swap(&mut self.world, other);
        }

        /// The scene, for the startup log line and the tests.
        #[must_use]
        pub fn world(&self) -> Option<&crate::world_scene::SceneDraw> {
            self.world.as_ref()
        }

        /// The same disjoint pair, with the scene **mutable**: the `Render.*` preferences
        /// whose owner is [`dereth_client_runtime::scene::SceneConfig::render`] live on the scene, and the device's
        /// two (`Render.TextureFiltering`, `Render.ScreenBrightness`) live on the `Gpu`, so one
        /// options-page Apply touches both.
        pub fn world_mut_and_gpu(
            &mut self,
        ) -> (Option<&mut crate::world_scene::SceneDraw>, &mut Gpu) {
            (self.world.as_mut(), &mut self.gpu)
        }

        /// Which adapter the device came up on, for the startup log line.
        #[must_use]
        pub fn adapter(&self) -> String {
            format!("{:?}", self.gpu.adapter_kind())
        }

        /// Whether the device is a software rasteriser (WARP, lavapipe) rather than a GPU.
        #[must_use]
        pub fn software(&self) -> bool {
            self.gpu.adapter_kind() == dereth_render::device::AdapterKind::Software
        }

        /// The adapter's own name, for the same line.
        #[must_use]
        pub fn adapter_name(&self) -> String {
            format!("{} ({})", self.gpu.adapter_name(), self.adapter())
        }

        /// Which backend this device is.
        #[must_use]
        pub fn backend(&self) -> dereth_render::device::Backend {
            self.gpu.backend()
        }

        /// Decode one retail surface and build the full-screen quad that shows it.
        ///
        /// # Errors
        /// [`RenderError::Device`] when the object is missing or will not decode, which is a
        /// startup failure rather than something to draw around.
        pub fn load_first_pixel_scene(
            &mut self,
            assets: &dyn AssetSource,
            id: DataId,
        ) -> Result<(), RenderError> {
            let bytes = assets
                .read(id)
                .map_err(|e| RenderError::Device(format!("reading {id:?}: {e}")))?;
            let rs = RenderSurface::decode_payload_in(assets.container_era_of(id), id, &bytes)
                .map_err(|e| RenderError::Device(format!("decoding {id:?}: {e}")))?;
            let payload = rs
                .payload(&bytes)
                .ok_or_else(|| RenderError::Device(format!("{id:?} has a truncated payload")))?;

            let format = PixelFormatId::from_raw(rs.format);
            let source = match format {
                PixelFormatId::Dxt1
                | PixelFormatId::Dxt2
                | PixelFormatId::Dxt3
                | PixelFormatId::Dxt4
                | PixelFormatId::Dxt5 => SourcePixels::Dxt {
                    format,
                    blocks: payload,
                },
                // The surface-format choice's palettised arms need a Palette, which is a
                // second dat object and a second decision about *which* palette; the first-pixel
                // quad deliberately uses a surface that needs neither.
                other => SourcePixels::Direct {
                    format: other,
                    bits: payload,
                    pitch: 0,
                },
            };
            let decoded = decode_surface(source, rs.width, rs.height)?;
            let texture = self.gpu.upload_texture(&decoded)?;

            let (w, h) = self.gpu.size();
            // The client's own four pixel rules, over the whole back buffer...
            let rect = ui::update_transform(0, 0, w, h, (w, h), (w, h));
            // ...then the renderer's D3D12 pixel-centre compensation, once and only once. Applying
            // it twice is as wrong as not at all.
            let rect = ui::compensate_for_d3d12(rect, (w, h));

            // FVF 0x142 -- float3 position, D3DCOLOR diffuse, float2 uv, 24 bytes.
            let mut vertices: Vec<u8> = Vec::with_capacity(6 * 24);
            let (l, r, b, t) = (rect.x, rect.right(), rect.y, rect.top());
            for (x, y, u, v) in [
                (l, t, 0.0f32, 0.0f32),
                (l, b, 0.0, 1.0),
                (r, b, 1.0, 1.0),
                (r, b, 1.0, 1.0),
                (r, t, 1.0, 0.0),
                (l, t, 0.0, 0.0),
            ] {
                vertices.extend_from_slice(&x.to_le_bytes());
                vertices.extend_from_slice(&y.to_le_bytes());
                vertices.extend_from_slice(&0.5f32.to_le_bytes());
                vertices.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
                vertices.extend_from_slice(&u.to_le_bytes());
                vertices.extend_from_slice(&v.to_le_bytes());
            }

            // Row 1 of the catalogue: an opaque textured surface.
            let surf = Surface {
                r#type: st::BASE1_IMAGE,
                ..Surface::default()
            };
            let ctx = SurfaceContext {
                vertex_format: VertexFormat::XyzDiffuseTex1,
                ..SurfaceContext::default()
            };
            let (mut key, alpha_ref) = PipelineKey::from_surface(&surf, ctx);
            // The vertices are already in clip space, so there is nothing to depth-test against.
            key.z_func = ZFunc::Always;
            key.z_write = false;

            self.scene = Some(FullScreenQuad {
                texture,
                vertices,
                key,
                alpha_ref,
            });
            Ok(())
        }

        /// True once [`SceneRenderer::load_first_pixel_scene`] has succeeded.
        #[must_use]
        pub fn has_scene(&self) -> bool {
            self.scene.is_some()
        }

        /// Prepare the graphics device for the lost-device check and any changed render preference.
        ///
        /// D3D12 has no `TestCooperativeLevel`: a device is lost through
        /// `GetDeviceRemovedReason`, and the reset path is `Gpu::resize`. Nothing here yet; the
        /// step exists so the frame order is the documented one.
        pub fn prepare_graphics_device(&mut self) {}

        /// Live Render.TextureFiltering owner shared by world, UI material requests and previews.
        pub fn set_texture_filtering(&mut self, preference: u32) {
            self.gpu.set_texture_filtering(preference);
        }

        #[must_use]
        pub fn texture_filtering(&self) -> u32 {
            self.gpu.texture_filtering()
        }

        /// Live `Render.ScreenBrightness` owner, whose clamp to `[-0.2, 1.0]` is
        /// `Gpu::set_gamma`'s.
        pub fn set_gamma(&mut self, brightness: f32) {
            self.gpu.set_gamma(brightness);
        }

        /// The current gamma value after clamping.
        #[must_use]
        pub fn gamma(&self) -> f32 {
            self.gpu.gamma()
        }

        /// Apply the presentation's logical full-screen/vsync pair to the next swap-chain flip.
        pub fn set_presentation_sync(&mut self, full_screen: bool, sync_to_refresh: bool) {
            self.gpu.set_presentation_sync(full_screen, sync_to_refresh);
        }

        /// The interval configured for the next real swap-chain presentation.
        #[must_use]
        pub fn present_sync_interval(&self) -> u32 {
            self.gpu.present_sync_interval()
        }

        /// The interval handed to the most recent real swap-chain presentation, or `None` for the
        /// headless offscreen target.
        #[must_use]
        pub fn last_present_sync_interval(&self) -> Option<u32> {
            self.gpu.last_present_sync_interval()
        }

        /// Beginning the client frame increments the scene timestamp, clears black with depth 1.0,
        /// `BeginScene()`.
        ///
        /// # Errors
        /// Any failure from the runtime.
        pub fn start_frame(&mut self) -> Result<(), RenderError> {
            if std::mem::take(&mut self.arena_wanted) {
                if let Some(world) = self.world.as_ref() {
                    world.reserve_upload_arena(&mut self.gpu)?;
                }
            }
            self.gpu.begin_frame()
        }

        /// Whether the window can be shown. While it is minimized nothing may be presented, so a
        /// world loaded meanwhile waits for the first frame drawn to reserve its upload arenas.
        pub fn set_window_shown(&mut self, shown: bool) {
            self.window_shown = shown;
        }

        /// Whether the window is in the background, from the next world drawn on: the remaster
        /// draws its world cheaply there, and as the player's settings ask again once the window
        /// is the active one.
        pub fn set_in_background(&mut self, background: bool) {
            #[cfg(feature = "remaster")]
            {
                self.background = background;
            }
            #[cfg(not(feature = "remaster"))]
            let _ = background;
        }

        /// Whether the world is hidden and the override view distance, pushed in once a frame by
        /// [`dereth_client_runtime::teleport::Teleport`].
        pub fn set_world_view_state(&mut self, hidden: bool, view_distance: Option<f32>) {
            self.world_hidden = hidden;
            self.view_distance = view_distance;
        }

        /// Whether the world is currently hidden, so a test can assert on it.
        #[must_use]
        pub const fn world_hidden(&self) -> bool {
            self.world_hidden
        }

        // ---- the creature-mode preview spaces ---------------------------------------------

        /// Create and initialize one named preview space. Returns true when this call created it.
        ///
        /// The client makes one per `Viewport` at layout time and destroys it with the
        /// element; here they outlive the screen, because the meshes and textures behind them are
        /// what cost and the char-gen wizard is entered and left repeatedly. A space built over
        /// data files since reopened (a patch, the world's overlay) is made anew over `assets`,
        /// so it does not keep dressing with records the old files lacked.
        pub fn ensure_preview(
            &mut self,
            id: PreviewId,
            assets: &std::sync::Arc<dereth_world_data::anim_assets::DatAnimAssets>,
        ) -> bool {
            if self.previews.get(&id).is_some_and(|s| s.built_over(assets)) {
                return false;
            }
            self.previews.insert(
                id,
                crate::preview::PreviewSpace::new(std::sync::Arc::clone(assets)),
            );
            true
        }

        /// The space, for a consumer that wants to move its camera or read its frame counter.
        #[must_use]
        pub fn preview(&self, id: PreviewId) -> Option<&crate::preview::PreviewSpace> {
            self.previews.get(&id)
        }

        /// See [`SceneRenderer::preview`].
        pub fn preview_mut(&mut self, id: PreviewId) -> Option<&mut crate::preview::PreviewSpace> {
            self.previews.get_mut(&id)
        }

        /// Advance a preview space by `dt` seconds and give any emitter its objects' scripts made
        /// a mesh. The meshes need the device, so this is called outside the frame bracket, as
        /// adding an object is.
        ///
        /// # Errors
        /// [`RenderError`] when a device resource cannot be created.
        pub fn preview_use_time(&mut self, id: PreviewId, dt: f64) -> Result<(), RenderError> {
            match self.previews.get_mut(&id) {
                Some(space) => {
                    space.use_time(dt);
                    space.bring_up_particles(&mut self.gpu)
                }
                None => Ok(()),
            }
        }

        /// Add an object to a preview space. Loading its setup needs the device, which is why this
        /// method lives here rather than on the space.
        ///
        /// Call it **outside** `begin_frame`/`end_frame`, with the rest of the client shell's UI preparation:
        /// `Gpu::upload_texture` runs a command list of its own.
        ///
        /// # Errors
        /// [`RenderError`] when a device resource cannot be created.
        pub fn add_preview_object(
            &mut self,
            id: PreviewId,
            store: &dereth_dat::RetailDatStore,
            setup: DataId,
        ) -> Result<Option<usize>, RenderError> {
            match self.previews.get_mut(&id) {
                Some(space) => space.add_object(store, &mut self.gpu, setup),
                None => Ok(None),
            }
        }

        /// Add an object and dress it from the defaults —
        /// [`crate::preview::PreviewSpace::add_object_dressed`].
        ///
        /// Same device rules as [`SceneRenderer::add_preview_object`]: outside the frame bracket.
        ///
        /// # Errors
        /// [`RenderError`] when a device resource cannot be created.
        pub fn add_preview_object_dressed(
            &mut self,
            id: PreviewId,
            store: &dereth_dat::RetailDatStore,
            setup: DataId,
            objdesc: Option<&dereth_animation::parts::ObjDesc>,
        ) -> Result<Option<usize>, RenderError> {
            // The paper doll and the portrait wear the same look as the body in the world.
            let look = self
                .world
                .as_ref()
                .and_then(crate::world_scene::SceneDraw::object_look);
            match self.previews.get_mut(&id) {
                Some(space) => space.add_object_dressed_in_look(
                    store,
                    &mut self.gpu,
                    setup,
                    objdesc,
                    look.as_ref().map(|(f, i)| (&**f, &**i)),
                ),
                None => Ok(None),
            }
        }

        /// How many objects the identify window's portrait space holds.
        ///
        /// The examine preview draws nothing at all when
        /// the space has no first object, so this being zero is the whole of "the panel stays as
        /// the UI left it" — which is what an appraised *item* must get.
        #[must_use]
        pub fn examine_preview_objects(&self) -> usize {
            self.previews
                .get(&PreviewId::Examine)
                .map_or(0, crate::preview::PreviewSpace::object_count)
        }

        /// Clear the identify window's preview space, so a test
        /// can take the model away and prove its instrument still reads zero.
        pub fn clear_examine_preview(&mut self) {
            if let Some(s) = self.previews.get_mut(&PreviewId::Examine) {
                s.remove_all_objects();
            }
        }

        /// The selection callback uses the same view-distance override as the normal world render,
        /// including its visible world-fade frames. No object projection during a hidden world.
        pub fn target_projection(
            &self,
            id: dereth_primitives::ObjectId,
            ws: Option<&dereth_client_runtime::world_state::WorldState>,
        ) -> Option<dereth_client_contract::target::Projection> {
            if self.world_hidden {
                return None;
            }
            let world = self.world.as_ref()?;
            let ws = ws?;
            dereth_render::camera::view_distance_override::with(self.view_distance, || {
                world.target_projection(ws, id, self.size())
            })
        }

        /// The objects the last world draw offered to the selection ray: those the cell walk
        /// reached and the view took in, which is what can be seen and clicked. `None` before a
        /// draw, or during a hidden world.
        pub fn drawn_objects(
            &self,
        ) -> Option<std::collections::BTreeSet<dereth_primitives::ObjectId>> {
            if self.world_hidden {
                return None;
            }
            self.world.as_ref()?.drawn_objects()
        }

        /// Where an object's own origin stands on screen; see
        /// `WorldScene::target_origin`. Nothing during a hidden world.
        pub fn target_origin(
            &self,
            id: dereth_primitives::ObjectId,
            ws: Option<&dereth_client_runtime::world_state::WorldState>,
        ) -> Option<(i32, i32)> {
            if self.world_hidden {
                return None;
            }
            let world = self.world.as_ref()?;
            let ws = ws?;
            dereth_render::camera::view_distance_override::with(self.view_distance, || {
                world.target_origin(ws, id, self.size())
            })
        }

        /// Where the point a name over an object stands on is on screen, and its depth as the
        /// world is drawn, where the world keeps one; see `SceneDraw::target_top`. Nothing during
        /// a hidden world.
        pub fn target_top(
            &self,
            id: dereth_primitives::ObjectId,
            ws: Option<&dereth_client_runtime::world_state::WorldState>,
        ) -> Option<(f32, f32, Option<f32>)> {
            if self.world_hidden {
                return None;
            }
            let world = self.world.as_ref()?;
            let ws = ws?;
            dereth_render::camera::view_distance_override::with(self.view_distance, || {
                world.target_top(ws, id, self.size())
            })
        }

        /// Draw the world scene when present and visible.
        ///
        /// # Errors
        /// Any failure from the runtime.
        pub fn draw_scene(
            &mut self,
            ws: Option<&dereth_client_runtime::world_state::WorldState>,
        ) -> Result<(), RenderError> {
            // Retail draws the world only while it is not hidden, and does nothing else, so the
            // teleport tunnel really does stop the 3D world being drawn — the UI overlay still
            // composites over the cleared frame. This is the smart box's own hiding, not a UI
            // element's hide flag: no element is involved.
            if self.world_hidden {
                return Ok(());
            }
            if self.world.is_some() && ws.is_some() {
                self.prepare_marks_white();
            }
            if let (Some(world), Some(ws)) = (&self.world, ws) {
                // The view-distance override flag selects
                // the override FOV distance over the normal FOV for the whole of the
                // world and sky passes.
                let gpu = &mut self.gpu;
                #[cfg(feature = "remaster")]
                world.set_remaster_background(self.background, gpu);
                let (marks, fills, white) =
                    (&self.world_marks, &self.world_fills, self.marks_white);
                dereth_render::camera::view_distance_override::with(self.view_distance, || {
                    world.draw(ws, gpu)?;
                    Self::draw_marks(world, ws, gpu, marks, fills, white)
                })?;
                // The ground markers, over the finished world and under the overlay, in the order
                // asked for: a later one lies over an earlier one.
                let markers: Vec<_> = self
                    .ground_markers
                    .iter()
                    .filter_map(|m| Some((*m, self.overlay_textures.get(&m.texture).copied()?)))
                    .collect();
                if !markers.is_empty() {
                    let key = self.marker_pipeline();
                    let (world, gpu) = (self.world.as_ref().expect("checked above"), &mut self.gpu);
                    for (marker, slot) in &markers {
                        dereth_render::camera::view_distance_override::with(
                            self.view_distance,
                            || world.draw_ground_marker(ws, gpu, marker, *slot, &key),
                        )?;
                    }
                }
                // The ground marks at places, over the markers, in the order asked for.
                let marks: Vec<_> = self
                    .ground_marks
                    .iter()
                    .filter_map(|m| Some((*m, self.overlay_textures.get(&m.texture).copied()?)))
                    .collect();
                if !marks.is_empty() {
                    let key = self.marker_pipeline();
                    let (world, gpu) = (self.world.as_ref().expect("checked above"), &mut self.gpu);
                    dereth_render::camera::view_distance_override::with(
                        self.view_distance,
                        || world.draw_ground_marks(ws, gpu, &marks, &key),
                    )?;
                }
                // The bands, over the marks, in the order asked for.
                if !self.world_bands.is_empty() {
                    let key = self.marker_pipeline();
                    let bands: Vec<_> = self
                        .world_bands
                        .iter()
                        .filter_map(|b| Some((b, self.overlay_textures.get(&b.texture).copied()?)))
                        .collect();
                    let (world, gpu) = (self.world.as_ref().expect("checked above"), &mut self.gpu);
                    dereth_render::camera::view_distance_override::with(
                        self.view_distance,
                        || world.draw_world_bands(ws, gpu, &bands, &key),
                    )?;
                }
                return Ok(());
            }
            let Some(scene) = &self.scene else {
                return Ok(());
            };
            // Sampler 1 = linear / clamp. The client's material asks for LINEAR filtering
            // with a linear sampler; clamp because this quad's UVs are exactly [0, 1]
            // and a wrap sampler would fetch across the seam at the far edge.
            self.gpu.bind_texture(scene.texture, 1);
            let view = ViewParams::default();
            let mut per_frame = PerFrameConstants::from_view(&view);
            per_frame.view_proj = glam_identity();
            per_frame.view = glam_identity();
            self.gpu.draw_dynamic(
                &scene.key,
                &DrawConstants {
                    alpha_ref: scene.alpha_ref,
                    ..DrawConstants::default()
                },
                &per_frame,
                &PerDrawConstants::identity(),
                &scene.vertices,
            )
        }

        /// Upload the white texel the marks are drawn with, the first time there are marks.
        fn prepare_marks_white(&mut self) {
            if self.marks_white.is_some()
                || (self.world_marks.is_empty() && self.world_fills.is_empty())
            {
                return;
            }
            let data = dereth_primitives::TextureData {
                width: 1,
                height: 1,
                format: dereth_primitives::TextureFormat::Bgra8,
                levels: vec![vec![0xFF, 0xFF, 0xFF, 0xFF]],
            };
            match self.gpu.upload_texture(&data) {
                Ok(slot) => self.marks_white = Some(slot),
                Err(e) => tracing::warn!("the world marks' texel would not upload: {e}"),
            }
        }

        /// The marks, in the world's viewport and with its camera, after the world: tested
        /// against its depth and writing none, so a wall or a hill in front of a mark hides it
        /// and marks never hide one another. A mark on top skips the test.
        fn draw_marks(
            world: &crate::world_scene::SceneDraw,
            ws: &dereth_client_runtime::world_state::WorldState,
            gpu: &mut Gpu,
            marks: &[crate::marks::WorldMark],
            fills: &[crate::marks::WorldFill],
            white: Option<TextureSlot>,
        ) -> Result<(), RenderError> {
            let Some(white) = white else {
                return Ok(());
            };
            if marks.is_empty() && fills.is_empty() {
                return Ok(());
            }
            let (w, h) = gpu.size();
            let viewport = world.effective_viewport(ws, w, h);
            let view = world.view_params(ws, w, h);
            let per_frame = PerFrameConstants::from_view(&view);
            let surf = Surface {
                r#type: st::BASE1_IMAGE,
                ..Surface::default()
            };
            let ctx = SurfaceContext {
                vertex_format: VertexFormat::XyzDiffuseTex1,
                ..SurfaceContext::default()
            };
            let (mut key, _) = PipelineKey::from_surface(&surf, ctx);
            key.z_write = false;
            key.alpha_blend = true;
            key.src_blend = dereth_render::pso::Blend::SrcAlpha;
            key.dst_blend = dereth_render::pso::Blend::InvSrcAlpha;
            key.cull = dereth_render::pso::Cull::None;
            key.fog = false;
            key.lighting = false;
            gpu.set_viewport(viewport);
            let mut result = Ok(());
            for mark in marks {
                let vertices =
                    crate::marks::mark_vertices(&view.view, view.fov_y_rad, viewport.height, mark);
                if vertices.is_empty() {
                    continue;
                }
                key.z_func = if mark.on_top {
                    ZFunc::Always
                } else {
                    ZFunc::LessEqual
                };
                // One white texel under CLAMP: the colour is the vertices'.
                gpu.bind_texture(white, 1);
                result = gpu.draw_dynamic(
                    &key,
                    &DrawConstants::default(),
                    &per_frame,
                    &PerDrawConstants::identity(),
                    &vertices,
                );
                if result.is_err() {
                    break;
                }
            }
            // The filled triangles, after the marks, drawn as they are.
            for fill in fills {
                if result.is_err() {
                    break;
                }
                let vertices = crate::marks::fill_vertices(fill);
                if vertices.is_empty() {
                    continue;
                }
                key.z_func = if fill.on_top {
                    ZFunc::Always
                } else {
                    ZFunc::LessEqual
                };
                gpu.bind_texture(white, 1);
                result = gpu.draw_dynamic(
                    &key,
                    &DrawConstants::default(),
                    &per_frame,
                    &PerDrawConstants::identity(),
                    &vertices,
                );
            }
            gpu.reset_viewport();
            result
        }

        /// Descriptor slots live, ever taken and available, against the heap's capacity.
        #[must_use]
        pub fn descriptor_usage(&self) -> dereth_render::device::DescriptorUsage {
            self.gpu.descriptor_usage()
        }

        /// The allocator's counters. `exhaustions` must be zero.
        #[must_use]
        pub fn descriptor_stats(&self) -> dereth_render::descriptor::DescriptorStats {
            self.gpu.descriptor_stats()
        }

        /// The texture table's counters, including the `cross_space_payload_collisions` census.
        #[must_use]
        pub fn texture_table_stats(&self) -> dereth_render::TextureTableStats {
            self.gpu.texture_table_stats()
        }

        /// Every live keyed texture on this device, sorted by space and payload.
        #[must_use]
        pub fn texture_keys(&self) -> Vec<dereth_render::TextureKey> {
            self.gpu.texture_keys()
        }

        /// How many draws bound each of the device's four samplers, so a test can
        /// assert *which* sampler this file chose rather than read the choice off the call site.
        /// Index 3 is `POINT`/`CLAMP`, which is the only one the glyph draw may use.
        #[must_use]
        pub fn sampler_binds(&self) -> [u64; ui::pixel_rules::UI_SAMPLER_COUNT] {
            self.gpu.sampler_binds()
        }

        /// Zero [`Self::sampler_binds`], so one frame's binds can be counted alone.
        pub fn clear_sampler_binds(&self) {
            self.gpu.clear_sampler_binds();
        }

        /// How many draws put a *detail* texture in texture stage 1, i.e. how many
        /// detail-surface bindings to stage 1 made by the frame. The census the
        /// detail-texture pass is measured by.
        #[must_use]
        pub fn stage1_binds(&self) -> u64 {
            self.gpu.stage1_binds()
        }

        /// Zero [`Self::stage1_binds`], so one frame's detail binds can be counted alone.
        pub fn clear_stage1_binds(&self) {
            self.gpu.clear_stage1_binds();
        }

        /// End the frame with the UI overlay, `EndScene`, and `Present`.
        ///
        /// # Errors
        /// Any failure from the runtime.
        pub fn end_frame(&mut self) -> Result<(), RenderError> {
            self.gpu.end_frame()
        }

        /// A frame that draws nothing: settle with the device, so what the frame's streaming
        /// uploaded goes out and what it released is freed without a drawn frame.
        ///
        /// # Errors
        /// Any failure from the runtime.
        pub fn settle(&mut self) -> Result<(), RenderError> {
            self.gpu.settle()
        }

        /// Whether the last frame found its window can't be seen.
        #[must_use]
        pub fn window_hidden(&self) -> bool {
            self.gpu.window_hidden()
        }

        /// How many draws the device has skipped because they failed.
        #[must_use]
        pub fn failed_draws(&self) -> u64 {
            self.gpu.failed_draws()
        }

        /// Read the last presented frame back and write it as a PNG.
        ///
        /// # Errors
        /// [`RenderError::Device`] for a read-back or an I/O failure.
        pub fn capture_png(&mut self, path: &Path) -> Result<(), RenderError> {
            let image = self.gpu.capture()?;
            let rgba = image.to_rgba();
            let io = |e: std::io::Error| RenderError::Device(format!("{}: {e}", path.display()));
            let file = std::fs::File::create(path).map_err(io)?;
            let mut enc =
                png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            // No ancillary chunks are written, so two runs over identical pixels produce identical
            // bytes -- which is what the acceptance gate measures.
            let mut w = enc
                .write_header()
                .map_err(|e| RenderError::Device(format!("png header: {e}")))?;
            w.write_image_data(&rgba)
                .map_err(|e| RenderError::Device(format!("png data: {e}")))?;
            Ok(())
        }

        /// The last presented frame's raw BGRA pixels, for a test that must compare two frames.
        ///
        /// # Errors
        /// Any failure from the runtime.
        pub fn capture_bgra(&mut self) -> Result<(u32, u32, Vec<u8>), RenderError> {
            let image = self.gpu.capture()?;
            Ok((image.width, image.height, image.bgra.clone()))
        }

        /// [`crate::world_scene::SceneDraw::server_object_digest`] on this renderer's scene and
        /// device; `None` with no scene.
        ///
        /// # Errors
        /// The device's own, reading a picture back.
        pub fn server_object_digest(&mut self) -> Result<Option<u64>, RenderError> {
            let Some(world) = self.world.as_ref() else {
                return Ok(None);
            };
            world.server_object_digest(&mut self.gpu).map(Some)
        }

        /// [`crate::world_scene::SceneDraw::baked_pictures_digest`],
        /// [`crate::world_scene::SceneDraw::body_digest`] and
        /// [`crate::world_scene::SceneDraw::sky_pictures_digest`] on this renderer's scene and
        /// device: the blocks', the body's and the sky's pictures; `None` with no scene.
        ///
        /// # Errors
        /// The device's own, reading a picture back.
        pub fn world_pictures_digest(
            &mut self,
        ) -> Result<Option<(u64, u64, Option<u64>)>, RenderError> {
            let Some(world) = self.world.as_ref() else {
                return Ok(None);
            };
            let blocks = world.baked_pictures_digest(&mut self.gpu)?;
            let body = world.body_digest(&mut self.gpu)?;
            let sky = world.sky_pictures_digest(&mut self.gpu)?;
            Ok(Some((blocks, body, sky)))
        }

        /// How many compressed mip chains this renderer's device has built in its uploads.
        #[must_use]
        pub fn system_chains_built(&self) -> u64 {
            self.gpu.system_chains_built()
        }

        /// How many non-black pixels the last frame produced, for the startup log line and for the
        /// windowed hand check.
        ///
        /// # Errors
        /// Any failure from the runtime.
        pub fn lit_pixel_count(&mut self) -> Result<usize, RenderError> {
            let image = self.gpu.capture()?;
            Ok(image
                .bgra
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0)
                .count())
        }

        /// The back buffer's extent.
        #[must_use]
        pub fn size(&self) -> (u32, u32) {
            self.gpu.size()
        }

        /// Resize the swap chain and rebuild size-dependent graphics state.
        ///
        /// This is [`dereth_render::device::Gpu::resize`], the device reset path;
        /// the client shell's `App::change_presentation` is the caller.
        ///
        /// # Errors
        /// Any failure from the runtime.
        pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
            // Drawing into a region, a new size is the region's screen's: the back buffer is the
            // window's around it, and stays as it is.
            if let Some(region) = self.region {
                if width == 0 || height == 0 {
                    return Err(RenderError::BadDimensions {
                        width,
                        height,
                        reason: "a presentation must have a non-zero extent",
                    });
                }
                self.set_inset(Some(dereth_primitives::Inset {
                    extent: (width, height),
                    ..region
                }));
                return Ok(());
            }
            let resized = self.gpu.resize(width, height);
            self.place_frames();
            resized
        }

        /// Draw the frames that follow into part of the back buffer, as a screen of their own
        /// ([`dereth_render::device::Gpu::set_inset`]); `None` over the whole of it again.
        pub fn set_inset(&mut self, region: Option<dereth_primitives::Inset>) {
            self.region = region;
            self.place_frames();
        }

        /// The part of the back buffer the frames draw into, while one is set.
        #[must_use]
        pub fn inset(&self) -> Option<dereth_primitives::Inset> {
            self.region
        }

        /// Lay the frames out for a screen `step` times smaller and draw them `step` times
        /// larger, over the back buffer or the region set in it: an interface with one size comes
        /// out larger, and what is drawn in three dimensions keeps the back buffer's own pixels.
        /// Returns whether [`Self::size`] changed.
        pub fn set_interface_scale(&mut self, step: u32) -> bool {
            let before = self.size();
            self.interface_scale = step.max(1);
            self.place_frames();
            self.size() != before
        }

        /// The step last set.
        #[must_use]
        pub fn interface_scale(&self) -> u32 {
            self.interface_scale
        }

        /// The size [`Self::resize`] takes: the back buffer's, or the region's screen's, whatever
        /// the interface's scale.
        #[must_use]
        pub fn window_extent(&self) -> (u32, u32) {
            self.region
                .map_or_else(|| self.gpu.target_size(), |r| r.extent)
        }

        /// Tell the device where the frames go: the host's region, enlarged by the interface's
        /// step.
        fn place_frames(&mut self) {
            self.gpu.set_inset(dereth_primitives::Inset::enlarged(
                self.region,
                self.gpu.target_size(),
                self.interface_scale,
            ));
        }

        /// Wait for the GPU before dropping any device resource.
        ///
        /// # Errors
        /// Any failure from the runtime.
        pub fn wait_idle(&mut self) -> Result<(), RenderError> {
            self.gpu.wait_idle()
        }
    }

    /// The overlay: any UI's textures and its drawing list. See `dereth_client_contract::overlay`.
    impl SceneRenderer {
        /// Upload an overlay texture, outside the frame bracket. An `Image` or `Glyphs` key is
        /// shared through the device's keyed table, so a resident key is a hit; a `Local` key is
        /// its own, so a resident one is released first and replaced.
        ///
        /// # Errors
        /// The device's own.
        pub fn overlay_upload(
            &mut self,
            texture: OverlayTexture,
            data: &dereth_primitives::TextureData,
        ) -> Result<(), RenderError> {
            let slot = match texture.space {
                OverlaySpace::Image | OverlaySpace::Glyphs => {
                    if self.overlay_textures.contains_key(&texture) {
                        return Ok(());
                    }
                    let key = if texture.space == OverlaySpace::Image {
                        dereth_render::TextureKey::ui(texture.key)
                    } else {
                        dereth_render::TextureKey::font_sheet(texture.key)
                    };
                    self.gpu.upload_texture_keyed(key, data)?
                }
                OverlaySpace::Local => {
                    if let Some(old) = self.overlay_textures.remove(&texture) {
                        let _ = self.gpu.release_texture(old);
                    }
                    self.gpu.upload_texture(data)?
                }
            };
            self.overlay_textures.insert(texture, slot);
            Ok(())
        }

        /// The device slot an overlay texture is resident in, for a test that reads it back.
        #[must_use]
        pub fn overlay_slot(&self, texture: OverlayTexture) -> Option<TextureSlot> {
            self.overlay_textures.get(&texture).copied()
        }

        /// Release an overlay texture.
        pub fn overlay_release(&mut self, texture: OverlayTexture) -> OverlayReleased {
            match self.overlay_textures.remove(&texture) {
                None => OverlayReleased::Absent,
                Some(slot) => match self.gpu.release_texture(slot) {
                    dereth_render::descriptor::Released::Freed => OverlayReleased::Freed,
                    dereth_render::descriptor::Released::StillLinked(_) => {
                        OverlayReleased::StillLinked
                    }
                    dereth_render::descriptor::Released::Unknown => OverlayReleased::Unknown,
                },
            }
        }

        /// The UI's three pipeline states. **Image**: row 1 of the catalogue -- an opaque
        /// textured surface -- with alpha blending on and the depth test off, matching the UI
        /// renderer's own state. **Invert**: the same state with one substitution, a white source
        /// under `INVDESTCOLOR`/`ZERO`, which leaves `1 - dest` in every colour channel.
        /// **Text**: the texture-font material, whose colour op is `TEXOP_SELECTARG2` with arg2
        /// `DIFFUSE`, so the colour comes entirely from the vertex and the sheet contributes only
        /// coverage.
        fn overlay_pipelines(&mut self) -> [PipelineKey; 3] {
            if let Some(p) = self.overlay_pipelines {
                return p;
            }
            let surf = Surface {
                r#type: st::BASE1_IMAGE,
                ..Surface::default()
            };
            let ctx = SurfaceContext {
                vertex_format: VertexFormat::XyzDiffuseTex1,
                ..SurfaceContext::default()
            };
            let (mut image, _) = PipelineKey::from_surface(&surf, ctx);
            image.z_func = ZFunc::Always;
            image.z_write = false;
            image.alpha_blend = true;
            image.src_blend = dereth_render::pso::Blend::SrcAlpha;
            image.dst_blend = dereth_render::pso::Blend::InvSrcAlpha;
            let mut invert = image;
            invert.src_blend = dereth_render::pso::Blend::InvDestColor;
            invert.dst_blend = dereth_render::pso::Blend::Zero;
            let text = dereth_render::font::TextBatch::new().pipeline_key();
            let p = [image, invert, text];
            self.overlay_pipelines = Some(p);
            p
        }

        /// Lay `markers` on the ground under their objects from the next drawn frame on, in that
        /// order, until the next call; none takes them away. Their textures are ones the front end
        /// uploaded to the overlay; one not resident is not drawn.
        pub fn set_ground_markers(
            &mut self,
            markers: &[dereth_client_contract::overlay::GroundMarker],
        ) {
            self.ground_markers = markers.to_vec();
        }

        /// Lay `marks` on the ground at their places from the next drawn frame on, over the ground
        /// markers and in that order, until the next call; none takes them away. Their textures
        /// are ones the front end uploaded to the overlay; one not resident is not drawn.
        pub fn set_ground_marks(&mut self, marks: &[dereth_client_contract::overlay::GroundMark]) {
            self.ground_marks = marks.to_vec();
        }

        /// Draw `bands` in the world from the next drawn frame on, over the ground marks and in
        /// that order, until the next call; none takes them away. Their textures are ones the front
        /// end uploaded to the overlay; one not resident is not drawn.
        pub fn set_world_bands(&mut self, bands: &[dereth_client_contract::overlay::WorldBand]) {
            self.world_bands = bands.to_vec();
        }

        /// The ground marker's pipeline state: the overlay's image state, but tested against the
        /// world's depth (so what stands in front of the marker hides it), writing none, and
        /// blended over what is drawn.
        fn marker_pipeline(&mut self) -> PipelineKey {
            if let Some(k) = self.marker_pipeline {
                return k;
            }
            let [image, _, _] = self.overlay_pipelines();
            let mut key = image;
            key.z_func = ZFunc::LessEqual;
            key.z_write = false;
            self.marker_pipeline = Some(key);
            key
        }

        /// Whether the world drawn this frame leaves its depth in the frame for the overlay to be
        /// tested against: always.
        fn world_depth_kept(&mut self) -> bool {
            true
        }

        /// Draw the overlay over the finished world, in order, inside the frame bracket. A batch
        /// whose texture is not resident draws nothing; a preview space that does not exist or
        /// holds no object draws nothing. A batch hidden behind the world is tested against the
        /// world's depth, writing none; where the world leaves no depth of its own it is drawn
        /// over everything, as the rest are.
        ///
        /// # Errors
        /// The device's own; the rest of the list is not drawn.
        pub fn draw_overlay(&mut self, items: &[OverlayItem]) -> Result<(), RenderError> {
            if items.is_empty() {
                return Ok(());
            }
            let [image, invert, text] = self.overlay_pipelines();
            let world_depth = self.world_depth_kept();
            let view = ViewParams::default();
            let mut per_frame = PerFrameConstants::from_view(&view);
            per_frame.view_proj = glam_identity();
            per_frame.view = glam_identity();
            for item in items {
                match item {
                    OverlayItem::Triangles {
                        material,
                        texture,
                        sampler,
                        depth,
                        vertices,
                        clip,
                    } => {
                        let Some(slot) = self.overlay_textures.get(texture).copied() else {
                            continue;
                        };
                        let mut key = match material {
                            OverlayMaterial::Image => image,
                            OverlayMaterial::Invert => invert,
                            OverlayMaterial::Text => text,
                        };
                        if *depth == OverlayDepth::World && world_depth {
                            key.z_func = ZFunc::LessEqual;
                            key.z_write = false;
                        }
                        self.gpu.bind_texture(slot, overlay_sampler_index(*sampler));
                        // A clipped batch sets its scissor and takes it away after; an unclipped
                        // one records nothing more than every batch did before batches clipped.
                        if clip.is_some() {
                            self.gpu.set_scissor(*clip);
                        }
                        self.gpu.draw_dynamic(
                            &key,
                            &DrawConstants::default(),
                            &per_frame,
                            &PerDrawConstants::identity(),
                            &overlay_vertex_bytes(vertices),
                        )?;
                        if clip.is_some() {
                            self.gpu.set_scissor(None);
                        }
                    }
                    OverlayItem::Preview { space, rect } => {
                        let Some(preview) = self.previews.get(space) else {
                            continue;
                        };
                        if preview.object_count() == 0 {
                            continue;
                        }
                        preview.draw(&mut self.gpu, *rect, self.view_distance, self.world_fov)?;
                    }
                }
            }
            Ok(())
        }
    }

    /// The device's sampler index for an overlay sampler: the UI's eight, POINT or LINEAR by
    /// each pair of address modes (`ui::pixel_rules::ui_surface_sampler_axes`' table).
    #[must_use]
    pub fn overlay_sampler_index(s: OverlaySampler) -> u32 {
        // Equal sizes and no rotation answer POINT; anything else answers LINEAR.
        let size = if s.point { (1, 1) } else { (1, 2) };
        ui::pixel_rules::ui_surface_sampler_axes((1, 1), size, false, (s.wrap_u, s.wrap_v))
    }

    #[cfg(test)]
    mod overlay_tests {
        use super::*;

        /// Each vertex is its position, its color and its texture coordinates, little-endian.
        #[test]
        fn an_overlay_vertex_is_written_as_its_24_byte_record() {
            let v = OverlayVertex {
                position: [1.0, -2.0, 0.5],
                color: 0x8040_20FF,
                uv: [0.25, 0.75],
            };
            let bytes = overlay_vertex_bytes(&[v, v]);
            let mut want = Vec::new();
            for f in [1.0f32, -2.0, 0.5] {
                want.extend_from_slice(&f.to_le_bytes());
            }
            want.extend_from_slice(&0x8040_20FFu32.to_le_bytes());
            for f in [0.25f32, 0.75] {
                want.extend_from_slice(&f.to_le_bytes());
            }
            assert_eq!(bytes[..24], want[..]);
            assert_eq!(bytes[24..], want[..]);
        }

        /// Each of the UI's eight sampler indices is one overlay sampler: the filter and the two
        /// address modes it names come back as that index.
        #[test]
        fn every_ui_sampler_is_exactly_one_overlay_sampler() {
            let mut seen = Vec::new();
            for point in [false, true] {
                for wrap_u in [false, true] {
                    for wrap_v in [false, true] {
                        let s = OverlaySampler {
                            point,
                            wrap_u,
                            wrap_v,
                        };
                        let i = overlay_sampler_index(s);
                        let (u, v) = ui::pixel_rules::ui_sampler_address_modes(i);
                        let wraps = |m: u32| m == ui::pixel_rules::TEXADDRESS_WRAP;
                        assert_eq!((wraps(u), wraps(v)), (wrap_u, wrap_v), "{s:?} -> {i}");
                        assert_eq!(
                            ui::pixel_rules::ui_sampler_filter(i)
                                == ui::pixel_rules::TEXFILTER_POINT,
                            point,
                            "{s:?} -> {i}"
                        );
                        seen.push(i);
                    }
                }
            }
            seen.sort_unstable();
            assert_eq!(seen, (0..8).collect::<Vec<u32>>());
            assert_eq!(
                overlay_sampler_index(OverlaySampler::POINT_CLAMP),
                ui::pixel_rules::UI_GLYPH_SAMPLER
            );
        }
    }

    /// The overlay's vertices as the 24-byte `XYZ | DIFFUSE | TEX1` records the device draws.
    #[must_use]
    pub fn overlay_vertex_bytes(vertices: &[OverlayVertex]) -> Vec<u8> {
        let mut out = vec![0; vertices.len() * 24];
        for (v, o) in vertices.iter().zip(out.as_chunks_mut::<24>().0) {
            o[0..4].copy_from_slice(&v.position[0].to_le_bytes());
            o[4..8].copy_from_slice(&v.position[1].to_le_bytes());
            o[8..12].copy_from_slice(&v.position[2].to_le_bytes());
            o[12..16].copy_from_slice(&v.color.to_le_bytes());
            o[16..20].copy_from_slice(&v.uv[0].to_le_bytes());
            o[20..24].copy_from_slice(&v.uv[1].to_le_bytes());
        }
        out
    }

    /// The identity matrix in the column-major array `PerFrameConstants` holds. The quad's vertices
    /// are already in clip space, exactly as `D3DFVF_XYZRHW` geometry would be.
    #[must_use]
    pub fn glam_identity() -> [f32; 16] {
        [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ]
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use dereth_dat::RetailDatStore;

        fn warp(width: u32, height: u32) -> Option<SceneRenderer> {
            match SceneRenderer::new(None, width, height) {
                Ok(r) => Some(r),
                Err(e) => {
                    eprintln!("skipping: no D3D12 WARP device available ({e})");
                    None
                }
            }
        }

        // Oracle: the retail dat files. The surface is 0x0600378B, a 256x256 DXT1 landscape
        // texture; the assertion is that it covers the whole back buffer, exercising the four
        // pixel rules together.
        #[test]
        #[cfg_attr(
            not(feature = "retail-dats"),
            ignore = "reads the retail dats: --features retail-dats"
        )]
        fn the_first_pixel_comes_from_a_retail_surface_and_fills_the_frame() {
            let dir = dereth_dat::testing::dat_dir();
            assert!(
                dereth_dat::testing::have_dats(),
                "the retail dats are this test's oracle and there are none at {} -- \
                 set DERETH_TEST_DAT_DIR",
                dir.display()
            );
            let Some(mut r) = warp(800, 600) else { return };
            let store = RetailDatStore::open_dir(&dir).expect("the retail dats open");
            r.load_first_pixel_scene(&store, DataId(FIRST_PIXEL_SURFACE))
                .expect("decodes");
            assert!(r.has_scene());

            r.prepare_graphics_device();
            r.start_frame().expect("begin");
            r.draw_scene(None).expect("draw");
            r.end_frame().expect("end");

            // The frame is cleared to black and the quad covers every pixel, so a lit count below
            // the full frame would mean the quad is short -- which is exactly the failure the
            // half-pixel compensation exists to prevent.
            let lit = r.lit_pixel_count().expect("capture");
            assert!(
                lit > 800 * 600 * 95 / 100,
                "the quad lit {lit} of 480000 pixels; a full-screen quad should light nearly all \
                 of them (a few texels of this texture are genuinely black)"
            );
        }

        // Oracle: the same capture, twice, in one process. The cross-process form of this is
        // tests/gpu/presentation/headless_capture_determinism.rs, which is the acceptance gate.
        #[test]
        fn two_captures_of_the_same_frame_are_identical() {
            let Some(mut r) = warp(64, 64) else { return };
            r.start_frame().expect("begin");
            r.end_frame().expect("end");
            let a = r.lit_pixel_count().expect("capture");
            let b = r.lit_pixel_count().expect("capture");
            assert_eq!(a, b);
            assert_eq!(a, 0, "starting the frame clears to black");
        }
    }
}
