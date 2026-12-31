//! The presentation seam: the device the frame loop draws through (`Presentation`), the
//! presentation a headless run has (`NullPresentation`), and the drawn world as the frame reads
//! and writes it (`Scene`, `SceneMut`).
//!
//! `Scene` is what the drawn world looks like from outside the device: the body, the census
//! lines, the sound listener, the environment options. `Presentation` is the device itself.
//!
//! Backend-neutral by construction: no method, type or argument here
//! names a graphics API.

use dereth_client_contract::overlay::{
    OverlayItem, OverlayReleased, OverlayTexture, PreviewLight, PreviewSpace,
};
use dereth_primitives::{CellId, DataId, Frame, Inset, ObjectId, Viewport};

/// The scene counters the three census lines in `App` print — `ViewerBlockReport`,
/// `ObjectReport` and `report_scene`.
///
/// Plain counters copied from the presentation, without exposing renderer-owned state to the
/// runtime. These ten fields describe the meshed world and server-object geometry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SceneCensus {
    pub blocks_meshed: usize,
    pub terrain_surfaces: usize,
    pub scenery_objects: usize,
    pub buildings: usize,
    pub static_objects: usize,
    pub object_triangles: usize,
    pub server_objects_animated: usize,
    pub server_objects_held: usize,
    pub server_object_setups: usize,
    pub server_object_triangles: usize,
}

/// A viewer's room a frame held no drawing of ([`Scene::room_not_drawn`]): the room, and the
/// block the landblock window stood on, which the drawing is ordered round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomNotDrawn {
    /// The room.
    pub room: dereth_primitives::CellId,
    /// The window's block, as `(x, y)`; `None` before the window has one.
    pub viewer_block: Option<(i32, i32)>,
}

impl RoomNotDrawn {
    /// The block whose room it is, as `(x, y)`.
    #[must_use]
    pub fn room_block(&self) -> (i32, i32) {
        let id = self.room.0;
        #[allow(clippy::cast_possible_wrap)] // a landblock index, 0..=255
        (((id >> 24) & 0xFF) as i32, ((id >> 16) & 0xFF) as i32)
    }

    /// How many blocks the room's block lies from the window's, the larger of the two axes.
    #[must_use]
    pub fn blocks_apart(&self) -> Option<i32> {
        let (rx, ry) = self.room_block();
        self.viewer_block
            .map(|(vx, vy)| (rx - vx).abs().max((ry - vy).abs()))
    }
}

/// The drawn world, seen from outside the device.
///
/// Implemented by the scene crate's world and by the device-free simulation. Everything here is either
/// plain data or a type from a crate that has no device in it (`dereth_animation`, `dereth_audio`,
/// `dereth_assets`, `dereth_physics`, `crate::character`).
pub trait Scene: std::fmt::Debug {
    /// The world state this scene draws: the application's, beside the drawing half.
    fn world(&self) -> &crate::world_state::WorldState;

    // ---------------------------------------------------------------------------------------
    // the local body
    // ---------------------------------------------------------------------------------------

    /// The local body, or `None` before `0xF746` has stood one up.
    fn character(&self) -> Option<&crate::character::Character>;

    // ---------------------------------------------------------------------------------------
    // what the census lines print
    // ---------------------------------------------------------------------------------------

    fn census(&self) -> SceneCensus;
    /// The world-object store's drawable count.
    fn server_object_count(&self) -> usize;
    /// The viewer's cell, which is what tells an indoor frame from an outdoor one.
    fn viewer_cell_id(&self) -> Option<CellId>;
    /// The landscape window's centre.
    fn viewer_block(&self) -> Option<(i32, i32)>;
    /// Whether a landblock within the player's reach is still waiting to be built. The portal
    /// tunnel is held while this is true. A scene that builds everything at once never is.
    fn loading_near_viewer(&self) -> bool {
        false
    }
    /// How many landblocks are still queued to be built.
    fn blocks_pending(&self) -> usize {
        0
    }
    /// The viewer's room the last frame held no drawing of, and so drew the world as from
    /// outdoors; `None` when it held it, or the viewer stood outdoors.
    fn room_not_drawn(&self) -> Option<RoomNotDrawn> {
        None
    }
    /// `WorldScene::env_cell_counts().1` — interior draw batches in the viewer's own cell.
    fn interior_batches(&self) -> usize;
    /// The ambient light the world is drawn with, with and without the floor under it
    /// ([`SceneMut::set_ambient_floor`]); `None` from a scene that draws no light.
    fn world_light(&self) -> Option<crate::frame_hook::WorldLight> {
        None
    }

    // ---------------------------------------------------------------------------------------
    // reads the UI and the HUD make
    // ---------------------------------------------------------------------------------------

    /// The map panel's displayed date and time pair.
    fn game_date_time(&self) -> Option<(String, String)>;
    /// The gameplay UI's FPS meter reads this frame rate.
    fn frame_rate_fps(&self) -> f32;
    /// …and the three degrade values the same meter formats beside it: whether the multiplier
    /// follows the frame rate, the automatic multiplier, and the user-supplied bias.
    fn degrade_meter(&self) -> (bool, f32, f32);
    /// The render preferences held by this scene.
    fn render_preferences(&self) -> crate::render_prefs::RenderPreferences;
    /// A server object's frame, for the sound placement and the selection geometry.
    fn server_object_frame(&self, id: ObjectId) -> Option<Frame>;
    /// The 3D viewport and the projection the frame is drawn with -- the smart box element's
    /// rectangle, not the window's. `(0, 0)` asks for the whole back buffer.
    fn effective_viewport(&self, width: u32, height: u32) -> Viewport;
    fn view_params(&self, width: u32, height: u32) -> dereth_client_contract::camera::ViewParams;
    /// The scene as the pick sweep reads it (`crate::pick::PickScene`).
    fn as_pick_scene(&self) -> &dyn crate::pick::PickScene;

    // ---------------------------------------------------------------------------------------
    // the draw's half of the selected-parts seam
    // ---------------------------------------------------------------------------------------

    fn take_selected_part_drawn(&self) -> bool;
    /// Set the object whose selected parts the draw tracks.
    fn set_selected_object_id(&self, id: Option<ObjectId>);

    // ---------------------------------------------------------------------------------------
    // the sound system's reads
    // ---------------------------------------------------------------------------------------

    fn listener(&self) -> dereth_audio::Listener;
    fn terrain_neighbourhood(&self) -> dereth_audio::TerrainNeighbourhood;
    fn character_sound_table(&self) -> Option<DataId>;
    fn region(&self) -> &dereth_assets::Region;
}

/// The writes on the drawn world, split off `Scene`, which is the reads
/// alone: the application holds the world state and the presentation the drawing half, so a
/// read-only view of the two (one shared borrow of each) can be a `Scene` without being able to
/// write, and only a view holding both mutably is a `SceneMut`.
pub trait SceneMut: Scene {
    /// The world state, writable. The writes that touch nothing but the
    /// simulation are its own methods (`look`, `follow_character_now`, the movement dispatch and
    /// its latch, object geometry and lighting, the motion-table swap, the body itself); what
    /// stays on this trait is what also reaches the drawing half.
    fn world_mut(&mut self) -> &mut crate::world_state::WorldState;
    fn take_sound_events(&mut self) -> Vec<crate::audio::SoundTrigger>;
    /// Whether the world is hidden this frame (the portal tunnel, a load): pushed in once a frame
    /// beside [`Presentation::set_world_view_state`]. A scene may build what is not drawn
    /// differently while it is, and must draw the same once it is shown.
    fn set_world_hidden(&mut self, hidden: bool) {
        let _ = hidden;
    }
    /// Whether the portal tunnel has been on the screen since the last frame: pushed in once a
    /// frame beside [`Self::set_world_hidden`]. While it has, the player has the tunnel to watch,
    /// and a scene may build on the frame what it builds off it while the world is hidden with
    /// nothing in its place.
    fn set_tunnel_shown(&mut self, shown: bool) {
        let _ = shown;
    }
    /// A floor under the ambient light the world is drawn with, `0xRRGGBB` (0 for none): each
    /// channel is drawn at least that bright. Pushed in once a frame, from the frame hook's step.
    fn set_ambient_floor(&mut self, floor: u32) {
        let _ = floor;
    }

    // ---------------------------------------------------------------------------------------
    // writes
    // ---------------------------------------------------------------------------------------

    /// The smart-box simulation step.
    fn update(
        &mut self,
        input: crate::camera::CameraInput,
        character: crate::character::CharacterInput,
        now: dereth_primitives::LocalTime,
        dt: f32,
    );
    /// The swept camera's frame becomes the render camera.
    fn apply_camera_translucency(&mut self);
    /// The landscape window's release of every block the player teleported away from.
    fn release_landscape_for_teleport(&mut self, destination: dereth_primitives::LandblockId);
    /// The barber panel's two local effects.
    fn replace_player_particle_script(&mut self, script: DataId) -> bool;
    /// The player system's process-owned environment presets.
    fn set_environment_override_state(
        &mut self,
        state: crate::environment::EnvironmentOverrideState,
    );
    fn sync_environment_override_flags(&mut self);
    /// The player module's three environment-change arms.
    fn set_always_daylight(&mut self, on: bool) -> bool;
    fn set_weather_enabled(&mut self, on: bool);
    fn set_world_fog(&mut self, on: bool) -> bool;
}

/// A presentation's failure, as the application reports it: the device's own message, and
/// whether the device is gone.
///
/// The trait returns this rather than a renderer's error type, so the application loop names no
/// renderer; a device presentation converts its errors on the way out, and the message the
/// application prints (`Display`) is the device error's own text, unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresentError {
    /// The device error's own text.
    pub message: String,
    /// The graphics device is gone, and nothing more can be drawn: the frame loop ends the run
    /// and tells the player.
    pub device_lost: bool,
}

impl PresentError {
    /// A failure with the device's message `message`; the device is still there.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            device_lost: false,
        }
    }

    /// The device is gone; `message` is what the device said of why.
    #[must_use]
    pub fn device_lost(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            device_lost: true,
        }
    }
}

impl std::fmt::Display for PresentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PresentError {}

/// The device, and every service the frame loop asks of it: the four device steps of the
/// documented frame order (`PrepareDevice`, `BeginFrame`, the world draw, `PresentFrame` -- see
/// [`crate::frame::FrameStep`]), the back buffer and its presentation parameters, the screenshot,
/// the preference names the device owns, and the world scene's lifetime.
///
/// What draws over the world -- the UI overlay, its textures, the preview spaces -- is the front
/// end's, and a front end that has one extends this trait with it.
///
/// Backend-neutral by construction: no method, type or argument here names a graphics API.
pub trait Presentation: std::fmt::Debug {
    /// For the accessors that hand the concrete device back to a front end or a test.
    fn as_any(&self) -> &dyn std::any::Any;
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;

    // ---------------------------------------------------------------------------------------
    // the frame bracket -- `FrameStep::PrepareDevice` .. `FrameStep::PresentFrame`
    // ---------------------------------------------------------------------------------------

    fn prepare_graphics_device(&mut self);
    fn start_frame(&mut self) -> Result<(), PresentError>;
    fn set_game_viewport(&mut self, viewport: Option<Viewport>);
    /// Draw the world half of the frame, from the world state the application owns.
    fn draw_scene(
        &mut self,
        world: Option<&crate::world_state::WorldState>,
    ) -> Result<(), PresentError>;
    fn end_frame(&mut self) -> Result<(), PresentError>;
    /// A frame that is not drawn, in place of the bracket: let go of what was gathered for it, and
    /// settle with the device what the frame did, so nothing waits for a drawn frame to be freed.
    fn skip_frame(&mut self) -> Result<(), PresentError> {
        Ok(())
    }
    /// Whether the window can be shown, as the host last said: false while it is minimized, when
    /// nothing is to be presented, not even the frames a world's loading would present itself.
    fn set_window_shown(&mut self, _shown: bool) {}
    /// Whether the last frame found its window can't be seen, so nothing waited for the display.
    fn window_hidden(&self) -> bool {
        false
    }
    /// Whether the window is in the background (not the active one), said before each frame's
    /// world is drawn: a presentation may draw the world more cheaply there.
    fn set_in_background(&mut self, _background: bool) {}
    /// How many draws the device has skipped because they failed, the rest of their frames drawn.
    fn failed_draws(&self) -> u64 {
        0
    }
    /// The last release of the shutdown sequence.
    fn wait_idle(&mut self) -> Result<(), PresentError>;

    // ---------------------------------------------------------------------------------------
    // the back buffer and the presentation parameters
    // ---------------------------------------------------------------------------------------

    fn size(&self) -> (u32, u32);
    fn resize(&mut self, width: u32, height: u32) -> Result<(), PresentError>;
    fn set_presentation_sync(&mut self, full_screen: bool, sync_to_refresh: bool);
    /// Draw the frames that follow into part of the back buffer, as a screen of their own: for a
    /// host that shows the game inside a view of its own window. While a region is set,
    /// [`Self::size`] and [`Self::resize`] are the region's screen's, and the back buffer stays
    /// the window's. `None` draws over the whole back buffer again. A presentation with no
    /// device has nothing to place.
    fn set_inset(&mut self, _region: Option<Inset>) {}
    /// The part of the back buffer the frames draw into, while one is set.
    fn inset(&self) -> Option<Inset> {
        None
    }
    /// Lay the frames that follow out for a screen `step` times smaller each way and draw them
    /// `step` times larger, over the same pixels: an interface with one size comes out larger, and
    /// the world, drawn through viewports, keeps the back buffer's own pixels. [`Self::size`] is
    /// then the smaller screen's, and [`Self::resize`] and [`Self::window_extent`] stay the
    /// window's. It is drawn inside the region [`Self::set_inset`] sets, when there is one. A step
    /// of 1 draws as if there were no such thing. Returns whether [`Self::size`] changed.
    fn set_interface_scale(&mut self, _step: u32) -> bool {
        false
    }
    /// The step last set ([`Self::set_interface_scale`]).
    fn interface_scale(&self) -> u32 {
        1
    }
    /// The size [`Self::resize`] last took: the window's, or the region's screen's, whatever the
    /// interface's scale.
    fn window_extent(&self) -> (u32, u32) {
        self.size()
    }
    /// How far the pointer moves in the window for each pixel of the screen the frames are laid
    /// out for, across and down: 1 at the interface's own size.
    fn pointer_scale(&self) -> (f64, f64) {
        let (window, screen) = (self.window_extent(), self.size());
        (
            f64::from(window.0) / f64::from(screen.0.max(1)),
            f64::from(window.1) / f64::from(screen.1.max(1)),
        )
    }
    /// Save the current back buffer as a PNG.
    ///
    /// # Errors
    /// Whatever the device answers; a presentation with no device answers `Ok(())`.
    fn capture_png(&mut self, path: &std::path::Path) -> Result<(), PresentError>;

    // ---------------------------------------------------------------------------------------
    // the preference names the device owns
    // ---------------------------------------------------------------------------------------

    fn texture_filtering(&self) -> u32;
    /// The renderers this build can create and the one drawing, for an options page's renderer
    /// choice; a presentation without a graphics device, or one with nothing to choose, offers
    /// none.
    fn renderer_status(&self) -> dereth_client_contract::options::renderer::RendererStatus {
        dereth_client_contract::options::renderer::RendererStatus::default()
    }
    /// Whether NVIDIA's DLSS library stands beside the client, which the client then names as
    /// NVIDIA's license asks; a presentation that cannot load it says not.
    fn dlss_carried(&self) -> bool {
        false
    }
    /// Whether an art pack is open, for the options page; a presentation without one says not.
    #[cfg(feature = "fidelity")]
    fn art_pack_open(&self) -> bool {
        false
    }
    /// Whether an art pack open is made for `land`, so it draws on a world laid there; a
    /// presentation without one says it is, having nothing to leave off.
    #[cfg(feature = "fidelity")]
    fn art_pack_made_for(&self, land: dereth_assets::art_pack::Land) -> bool {
        let _ = land;
        true
    }
    /// The device-owned `Render.*` names alone.
    fn apply_device_preference_requests(
        &mut self,
        requests: Vec<dereth_client_contract::UiRequest>,
    ) -> Vec<dereth_client_contract::UiRequest>;
    /// The device-owned names **and** the scene-owned ones.
    fn apply_render_preference_requests(
        &mut self,
        requests: Vec<dereth_client_contract::UiRequest>,
    ) -> Vec<dereth_client_contract::UiRequest>;

    // ---------------------------------------------------------------------------------------
    // the world scene's lifetime
    // ---------------------------------------------------------------------------------------

    /// Stand one decoded surface up as the whole scene.
    ///
    /// # Errors
    /// When the surface is missing or will not decode.
    fn load_first_pixel_scene(
        &mut self,
        assets: &dyn dereth_primitives::AssetSource,
        id: DataId,
    ) -> Result<(), PresentError>;
    /// Build the world around a landblock.
    ///
    /// # Errors
    /// When the region, the landblock or a device resource is unavailable.
    ///
    /// The world state it builds is handed back in `world`, which the application owns; the
    /// drawing half stays here. A presentation with no device leaves `world` as it was.
    fn load_world(
        &mut self,
        store: &std::sync::Arc<dereth_dat::RetailDatStore>,
        cfg: crate::scene::SceneConfig,
        world: &mut Option<crate::world_state::WorldState>,
    ) -> Result<(), dereth_world_data::landblock::WorldError>;
    /// Returns the number of textures released. The world state goes with the drawing half: a
    /// presentation that had a scene clears `world`.
    fn release_world(&mut self, world: &mut Option<crate::world_state::WorldState>) -> u32;
    /// Build the landblocks the window scrolled onto this frame.
    ///
    /// # Errors
    /// When a landblock will not build.
    fn stream_world(
        &mut self,
        store: &dereth_dat::RetailDatStore,
        world: Option<&mut crate::world_state::WorldState>,
    ) -> Result<(), dereth_world_data::landblock::WorldError>;
    /// The server objects `creates` names (each its setup and description) are about to be
    /// built, as this frame's messages are taken in: what their pictures will need may be made
    /// now, together, so that each build takes it ready. Nothing is drawn or changed otherwise.
    fn make_object_chains(
        &mut self,
        _store: &std::sync::Arc<dereth_dat::RetailDatStore>,
        _world: Option<&mut crate::world_state::WorldState>,
        _creates: &[(dereth_primitives::DataId, &dereth_protocol::types::ObjDesc)],
    ) {
    }
    /// # Errors
    /// When an object's geometry will not build.
    fn sync_objects(
        &mut self,
        store: &std::sync::Arc<dereth_dat::RetailDatStore>,
        stream: &mut crate::objects::ObjectStream,
        world: Option<&mut crate::world_state::WorldState>,
    ) -> Result<(), dereth_world_data::landblock::WorldError>;
    /// # Errors
    /// As [`Presentation::sync_objects`].
    fn prepare_object_dispatch(
        &mut self,
        store: &std::sync::Arc<dereth_dat::RetailDatStore>,
        stream: &mut crate::objects::ObjectStream,
        world: Option<&mut crate::world_state::WorldState>,
    ) -> Result<(), dereth_world_data::landblock::WorldError>;
    /// Poll changed render preferences and apply any requested scene rebuilds.
    ///
    /// # Errors
    /// When the rebuild a changed preference asked for fails.
    fn update_render_preferences(
        &mut self,
        store: &dereth_dat::RetailDatStore,
        world: Option<&mut crate::world_state::WorldState>,
    ) -> Result<crate::frame_events::RenderPrefWork, dereth_world_data::landblock::WorldError>;
    /// Set whether the world is hidden and the optional view-distance override.
    fn set_world_view_state(&mut self, hidden: bool, view_distance: Option<f32>);
    /// Whether the presentation draws the world's objects, so that the other era's look can be
    /// asked of it and the application works its verdicts out ([`Self::offer_object_identity`]).
    fn draws_objects(&self) -> bool {
        true
    }
    /// The object identity verdicts the application worked out for its store
    /// ([`crate::object_identity::IdentityBuild`]), for the world loaded now and every one after:
    /// the other era's look is drawn with them. A presentation that draws no world drops them.
    fn offer_object_identity(
        &mut self,
        identity: std::sync::Arc<crate::object_identity::ObjectIdentity>,
    ) {
        let _ = identity;
    }
    /// The art packs the application was told of (`--art-pack`, `DERETH_ART_PACK` or
    /// `[Fidelity] ArtPack`), each a folder or the file it was packed into, bottom first: a
    /// presentation that draws art packs opens them as one, a later pack's models, grounds,
    /// materials and lighting winning over an earlier one's, and draws its models in place of
    /// the objects they replace in the world loaded now and every one after. A presentation that
    /// draws none ignores them.
    fn offer_art_packs(&mut self, packs: &[std::path::PathBuf]) {
        let _ = packs;
    }
    /// The player's look file, beside the preferences: a presentation that lays a look over
    /// retail's light reads it, and reads it again whenever what it holds changes. A presentation
    /// that lays none ignores it.
    fn offer_look_file(&mut self, file: &std::path::Path) {
        let _ = file;
    }

    // ---------------------------------------------------------------------------------------
    // what a report and a performance capture say about the frame
    // ---------------------------------------------------------------------------------------

    /// How the frame is drawn, for `@report` and `@perfcapture`: the renderer and the adapter,
    /// the remaster and its options, the art pack, and where the
    /// frame is drawn from for the camera in `world`. A presentation with no device knows none of
    /// it.
    fn render_context(
        &self,
        world: Option<&crate::world_state::WorldState>,
    ) -> crate::report::RenderContext {
        let _ = world;
        crate::report::RenderContext::default()
    }
    /// What the presentation's own parts of the last frame took and drew, for `@perfcapture`:
    /// asked only while a capture records. `None` from a presentation that does not time them.
    fn frame_costs(&mut self) -> Option<crate::report::PresentCosts> {
        None
    }

    // ---------------------------------------------------------------------------------------
    // the overlay, any UI's -- see `dereth_client_contract::overlay`
    // ---------------------------------------------------------------------------------------

    /// Upload `data` under `texture`, outside the frame bracket. An `Image` or `Glyphs` key that
    /// is already resident is a hit and uploads nothing; a resident `Local` key is replaced.
    ///
    /// # Errors
    /// Whatever the device answers.
    fn overlay_upload(
        &mut self,
        texture: OverlayTexture,
        data: &dereth_primitives::TextureData,
    ) -> Result<(), PresentError>;
    /// Release the texture uploaded under `texture`.
    fn overlay_release(&mut self, texture: OverlayTexture) -> OverlayReleased;
    /// Draw the overlay over the finished world, inside the frame bracket, in order. A batch
    /// naming a texture that is not resident draws nothing.
    ///
    /// # Errors
    /// Whatever the device answers; the rest of the list is not drawn.
    fn draw_overlay(&mut self, items: &[OverlayItem]) -> Result<(), PresentError>;
    /// Lay `marker` on the ground under its object for the frames until the next call; `None`
    /// takes it away. A presentation with no world draws nothing.
    fn set_ground_markers(&mut self, markers: &[dereth_client_contract::overlay::GroundMarker]) {
        let _ = markers;
    }
    /// Lay `marks` on the ground at their places for the frames until the next call, over the
    /// ground markers, a later one over an earlier one; none takes them away. A presentation with
    /// no world draws nothing.
    fn set_ground_marks(&mut self, marks: &[dereth_client_contract::overlay::GroundMark]) {
        let _ = marks;
    }
    /// Draw `bands` in the world for the frames until the next call, over the ground marks, in
    /// that order; none takes them away. A presentation with no world draws nothing.
    fn set_world_bands(&mut self, bands: &[dereth_client_contract::overlay::WorldBand]) {
        let _ = bands;
    }

    // ---------------------------------------------------------------------------------------
    // the preview spaces -- small 3D scenes a UI draws into its overlay
    // ---------------------------------------------------------------------------------------

    /// Build the space if it does not exist, or anew if it was built over other `assets` (a
    /// reopen of the data files makes new ones). `true` when this call created it.
    fn preview_ensure(
        &mut self,
        id: PreviewSpace,
        assets: &std::sync::Arc<dereth_world_data::anim_assets::DatAnimAssets>,
    ) -> bool;
    fn preview_set_light(
        &mut self,
        id: PreviewSpace,
        light: PreviewLight,
        intensity: f32,
        direction: dereth_primitives::Vec3,
    );
    fn preview_use_sharp_mode(&mut self, id: PreviewSpace);
    fn preview_use_world_fov(&mut self, id: PreviewSpace);
    /// Give the space a field of view of its own, `radians` high, whatever the world's camera
    /// does: a front end whose previews have their own lens.
    fn preview_set_fov(&mut self, id: PreviewSpace, radians: f32);
    fn preview_set_camera_position(&mut self, id: PreviewSpace, position: dereth_primitives::Vec3);
    fn preview_set_camera_direction(
        &mut self,
        id: PreviewSpace,
        direction: dereth_primitives::Vec3,
    );
    fn preview_set_camera_direction_degrees(
        &mut self,
        id: PreviewSpace,
        degrees: dereth_primitives::Vec3,
    );
    fn preview_remove_all_objects(&mut self, id: PreviewSpace);
    /// Whether the world's objects are drawn with another era's look (`[Render] Objects`), which
    /// the preview spaces' dressed objects wear too.
    fn objects_in_other_look(&self) -> bool {
        false
    }
    /// # Errors
    /// Whatever the device answers while baking the object's meshes.
    fn preview_add_object(
        &mut self,
        id: PreviewSpace,
        store: &dereth_dat::RetailDatStore,
        setup: DataId,
    ) -> Result<Option<usize>, PresentError>;
    /// # Errors
    /// As `Presentation::preview_add_object`.
    fn preview_add_object_dressed(
        &mut self,
        id: PreviewSpace,
        store: &dereth_dat::RetailDatStore,
        setup: DataId,
        objdesc: Option<&dereth_animation::parts::ObjDesc>,
    ) -> Result<Option<usize>, PresentError>;
    fn preview_set_heading(&mut self, id: PreviewSpace, index: usize, degrees: f32);
    fn preview_set_scale(&mut self, id: PreviewSpace, index: usize, scale: f32);
    fn preview_set_sequence_animation(
        &mut self,
        id: PreviewSpace,
        index: usize,
        animation: DataId,
        clear: bool,
        low_frame: i32,
        framerate: f32,
    ) -> bool;
    fn preview_clear_sequence_anims(&mut self, id: PreviewSpace, index: usize);
    fn preview_has_anims(&self, id: PreviewSpace, index: usize) -> bool;
    fn preview_use_time(&mut self, id: PreviewSpace, dt: f64);
    /// The current frame number of preview object `index`.
    fn preview_curr_frame_number(&self, id: PreviewSpace, index: usize) -> Option<u32>;
    /// The preview object's bounding box, which the identify portrait frames its camera from.
    fn preview_object_bounding_box(
        &self,
        id: PreviewSpace,
        index: usize,
        store: &dereth_dat::RetailDatStore,
    ) -> Option<dereth_physics::geom::BBox>;
    /// The doll's live part array, for the selection blink.
    fn preview_part_array_mut(
        &mut self,
        id: PreviewSpace,
        index: usize,
    ) -> Option<&mut dereth_animation::parts::PartArray>;

    /// The drawn world as one read-only view: the application's world state beside this
    /// presentation's drawing half. `None` when either is missing.
    fn scene<'a>(
        &'a self,
        world: Option<&'a crate::world_state::WorldState>,
    ) -> Option<Box<dyn Scene + 'a>>;
    /// …and the same view with both halves writable.
    fn scene_mut<'a>(
        &'a mut self,
        world: Option<&'a mut crate::world_state::WorldState>,
    ) -> Option<Box<dyn SceneMut + 'a>>;
}

/// How many times a `NullPresentation` was asked for each device step.
///
/// The headless path performs no work, but it is still *asked*, and the fourteen `FrameStep`s are
/// still recorded in order. These counters are what lets a test say the frame reached the device
/// steps rather than only that it did not crash. The overlay's counters are counted by the front
/// end that draws one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NullPresentationCounts {
    pub prepare_graphics_device: u64,
    pub start_frame: u64,
    pub set_game_viewport: u64,
    pub draw_scene: u64,
    /// How many of those draws were asked while the world was shown: a device draws no world
    /// while it is hidden ([`Presentation::set_world_view_state`]).
    pub world_drawn: u64,
    pub draw_ui: u64,
    pub end_frame: u64,
    pub skip_frame: u64,
    pub wait_idle: u64,
    pub resize: u64,
    pub prepare_ui: u64,
    pub release_ui_textures: u64,
    pub set_movie_frame: u64,
    pub set_drawn_picture: u64,
    pub capture_png: u64,
    pub load_world: u64,
    pub release_world: u64,
    pub stream_world: u64,
    pub sync_objects: u64,
    pub prepare_object_dispatch: u64,
    pub update_render_preferences: u64,
    pub preview_calls: u64,
    pub overlay_uploads: u64,
    pub overlay_releases: u64,
    pub draw_overlay: u64,
    /// How many marks the world was last given to draw (a front end's own, such as plugins').
    pub world_marks: u64,
    /// How many filled triangles the world was last given to draw.
    pub world_fill_triangles: u64,
}

/// The presentation a headless `App` gets: it draws nothing and holds no scene, and records what
/// it was asked to do.
///
/// It is deliberately **not** a silent stub. `NullPresentation::size` answers the extent it was
/// constructed with, so a UI lays out against a real display rectangle exactly as it does with a
/// device, and every device step increments its counter.
#[derive(Debug, Clone, Default)]
pub struct NullPresentation {
    size: (u32, u32),
    /// How many times larger than its own size the interface is drawn, past the first.
    enlarged: u32,
    texture_filtering: u32,
    counts: NullPresentationCounts,
    /// Whether the application last said the world is hidden.
    world_hidden: bool,
    ground_markers: Vec<dereth_client_contract::overlay::GroundMarker>,
    ground_marks: Vec<dereth_client_contract::overlay::GroundMark>,
    world_bands: Vec<dereth_client_contract::overlay::WorldBand>,
    /// Told when this presentation is dropped.
    #[cfg(test)]
    pub(crate) drop_log: Option<std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>>,
    /// What the next frame's end answers, in place of success.
    #[cfg(test)]
    pub(crate) end_frame_fails: Option<PresentError>,
}

#[cfg(test)]
impl Drop for NullPresentation {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.borrow_mut().push("device");
        }
    }
}

impl NullPresentation {
    /// A presentation whose back buffer is `width` x `height` and which draws nothing.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            size: (width, height),
            enlarged: 0,
            texture_filtering: 0,
            counts: NullPresentationCounts::default(),
            world_hidden: false,
            ground_markers: Vec::new(),
            ground_marks: Vec::new(),
            world_bands: Vec::new(),
            #[cfg(test)]
            drop_log: None,
            #[cfg(test)]
            end_frame_fails: None,
        }
    }

    /// What this presentation has been asked to do.
    #[must_use]
    pub const fn counts(&self) -> NullPresentationCounts {
        self.counts
    }

    /// The counters, for a front end that asks this presentation for its overlay too.
    pub fn counts_mut(&mut self) -> &mut NullPresentationCounts {
        &mut self.counts
    }

    /// The ground markers last asked for, as a world would draw them.
    #[must_use]
    pub fn ground_markers(&self) -> &[dereth_client_contract::overlay::GroundMarker] {
        &self.ground_markers
    }

    /// The ground marks last asked for, as a world would draw them.
    #[must_use]
    pub fn ground_marks(&self) -> &[dereth_client_contract::overlay::GroundMark] {
        &self.ground_marks
    }

    /// The bands last asked for, as a world would draw them.
    #[must_use]
    pub fn world_bands(&self) -> &[dereth_client_contract::overlay::WorldBand] {
        &self.world_bands
    }
}

impl Presentation for NullPresentation {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn prepare_graphics_device(&mut self) {
        self.counts.prepare_graphics_device += 1;
    }
    fn start_frame(&mut self) -> Result<(), PresentError> {
        self.counts.start_frame += 1;
        Ok(())
    }
    fn set_game_viewport(&mut self, _viewport: Option<Viewport>) {
        self.counts.set_game_viewport += 1;
    }
    fn draw_scene(
        &mut self,
        _world: Option<&crate::world_state::WorldState>,
    ) -> Result<(), PresentError> {
        self.counts.draw_scene += 1;
        if !self.world_hidden {
            self.counts.world_drawn += 1;
        }
        Ok(())
    }
    fn end_frame(&mut self) -> Result<(), PresentError> {
        self.counts.end_frame += 1;
        #[cfg(test)]
        if let Some(e) = self.end_frame_fails.take() {
            return Err(e);
        }
        Ok(())
    }
    fn skip_frame(&mut self) -> Result<(), PresentError> {
        self.counts.skip_frame += 1;
        Ok(())
    }
    fn wait_idle(&mut self) -> Result<(), PresentError> {
        self.counts.wait_idle += 1;
        Ok(())
    }
    fn draws_objects(&self) -> bool {
        false
    }

    fn size(&self) -> (u32, u32) {
        Inset::enlarged(None, self.size, self.interface_scale()).map_or(self.size, |r| r.extent)
    }
    fn set_interface_scale(&mut self, step: u32) -> bool {
        let before = self.size();
        self.enlarged = step.saturating_sub(1);
        self.size() != before
    }
    fn interface_scale(&self) -> u32 {
        self.enlarged + 1
    }
    fn window_extent(&self) -> (u32, u32) {
        self.size
    }
    fn resize(&mut self, width: u32, height: u32) -> Result<(), PresentError> {
        self.counts.resize += 1;
        self.size = (width, height);
        Ok(())
    }
    fn set_presentation_sync(&mut self, _full_screen: bool, _sync_to_refresh: bool) {}
    fn capture_png(&mut self, _path: &std::path::Path) -> Result<(), PresentError> {
        self.counts.capture_png += 1;
        Ok(())
    }

    fn overlay_upload(
        &mut self,
        _texture: OverlayTexture,
        _data: &dereth_primitives::TextureData,
    ) -> Result<(), PresentError> {
        self.counts.overlay_uploads += 1;
        Ok(())
    }
    fn overlay_release(&mut self, _texture: OverlayTexture) -> OverlayReleased {
        self.counts.overlay_releases += 1;
        OverlayReleased::Absent
    }
    fn draw_overlay(&mut self, _items: &[OverlayItem]) -> Result<(), PresentError> {
        self.counts.draw_overlay += 1;
        Ok(())
    }
    fn set_ground_markers(&mut self, markers: &[dereth_client_contract::overlay::GroundMarker]) {
        self.ground_markers = markers.to_vec();
    }
    fn set_ground_marks(&mut self, marks: &[dereth_client_contract::overlay::GroundMark]) {
        self.ground_marks = marks.to_vec();
    }
    fn set_world_bands(&mut self, bands: &[dereth_client_contract::overlay::WorldBand]) {
        self.world_bands = bands.to_vec();
    }

    fn preview_ensure(
        &mut self,
        _id: PreviewSpace,
        _assets: &std::sync::Arc<dereth_world_data::anim_assets::DatAnimAssets>,
    ) -> bool {
        self.counts.preview_calls += 1;
        false
    }
    fn preview_set_light(
        &mut self,
        _id: PreviewSpace,
        _light: PreviewLight,
        _intensity: f32,
        _direction: dereth_primitives::Vec3,
    ) {
        self.counts.preview_calls += 1;
    }
    fn preview_use_sharp_mode(&mut self, _id: PreviewSpace) {
        self.counts.preview_calls += 1;
    }
    fn preview_use_world_fov(&mut self, _id: PreviewSpace) {
        self.counts.preview_calls += 1;
    }
    fn preview_set_fov(&mut self, _id: PreviewSpace, _radians: f32) {
        self.counts.preview_calls += 1;
    }
    fn preview_set_camera_position(
        &mut self,
        _id: PreviewSpace,
        _position: dereth_primitives::Vec3,
    ) {
        self.counts.preview_calls += 1;
    }
    fn preview_set_camera_direction(
        &mut self,
        _id: PreviewSpace,
        _direction: dereth_primitives::Vec3,
    ) {
        self.counts.preview_calls += 1;
    }
    fn preview_set_camera_direction_degrees(
        &mut self,
        _id: PreviewSpace,
        _degrees: dereth_primitives::Vec3,
    ) {
        self.counts.preview_calls += 1;
    }
    fn preview_remove_all_objects(&mut self, _id: PreviewSpace) {
        self.counts.preview_calls += 1;
    }
    fn preview_add_object(
        &mut self,
        _id: PreviewSpace,
        _store: &dereth_dat::RetailDatStore,
        _setup: DataId,
    ) -> Result<Option<usize>, PresentError> {
        self.counts.preview_calls += 1;
        Ok(None)
    }
    fn preview_add_object_dressed(
        &mut self,
        _id: PreviewSpace,
        _store: &dereth_dat::RetailDatStore,
        _setup: DataId,
        _objdesc: Option<&dereth_animation::parts::ObjDesc>,
    ) -> Result<Option<usize>, PresentError> {
        self.counts.preview_calls += 1;
        Ok(None)
    }
    fn preview_set_heading(&mut self, _id: PreviewSpace, _index: usize, _degrees: f32) {
        self.counts.preview_calls += 1;
    }
    fn preview_set_scale(&mut self, _id: PreviewSpace, _index: usize, _scale: f32) {
        self.counts.preview_calls += 1;
    }
    fn preview_set_sequence_animation(
        &mut self,
        _id: PreviewSpace,
        _index: usize,
        _animation: DataId,
        _clear: bool,
        _low_frame: i32,
        _framerate: f32,
    ) -> bool {
        self.counts.preview_calls += 1;
        false
    }
    fn preview_clear_sequence_anims(&mut self, _id: PreviewSpace, _index: usize) {
        self.counts.preview_calls += 1;
    }
    fn preview_has_anims(&self, _id: PreviewSpace, _index: usize) -> bool {
        false
    }
    fn preview_use_time(&mut self, _id: PreviewSpace, _dt: f64) {
        self.counts.preview_calls += 1;
    }
    fn preview_curr_frame_number(&self, _id: PreviewSpace, _index: usize) -> Option<u32> {
        None
    }
    fn preview_object_bounding_box(
        &self,
        _id: PreviewSpace,
        _index: usize,
        _store: &dereth_dat::RetailDatStore,
    ) -> Option<dereth_physics::geom::BBox> {
        None
    }
    fn preview_part_array_mut(
        &mut self,
        _id: PreviewSpace,
        _index: usize,
    ) -> Option<&mut dereth_animation::parts::PartArray> {
        None
    }

    fn texture_filtering(&self) -> u32 {
        self.texture_filtering
    }
    fn apply_device_preference_requests(
        &mut self,
        requests: Vec<dereth_client_contract::UiRequest>,
    ) -> Vec<dereth_client_contract::UiRequest> {
        requests
    }
    fn apply_render_preference_requests(
        &mut self,
        requests: Vec<dereth_client_contract::UiRequest>,
    ) -> Vec<dereth_client_contract::UiRequest> {
        requests
    }

    fn load_first_pixel_scene(
        &mut self,
        _assets: &dyn dereth_primitives::AssetSource,
        _id: DataId,
    ) -> Result<(), PresentError> {
        Ok(())
    }
    fn load_world(
        &mut self,
        _store: &std::sync::Arc<dereth_dat::RetailDatStore>,
        _cfg: crate::scene::SceneConfig,
        _world: &mut Option<crate::world_state::WorldState>,
    ) -> Result<(), dereth_world_data::landblock::WorldError> {
        self.counts.load_world += 1;
        Ok(())
    }
    fn release_world(&mut self, _world: &mut Option<crate::world_state::WorldState>) -> u32 {
        self.counts.release_world += 1;
        0
    }
    fn stream_world(
        &mut self,
        _store: &dereth_dat::RetailDatStore,
        _world: Option<&mut crate::world_state::WorldState>,
    ) -> Result<(), dereth_world_data::landblock::WorldError> {
        self.counts.stream_world += 1;
        Ok(())
    }
    fn sync_objects(
        &mut self,
        _store: &std::sync::Arc<dereth_dat::RetailDatStore>,
        _stream: &mut crate::objects::ObjectStream,
        _world: Option<&mut crate::world_state::WorldState>,
    ) -> Result<(), dereth_world_data::landblock::WorldError> {
        self.counts.sync_objects += 1;
        Ok(())
    }
    fn prepare_object_dispatch(
        &mut self,
        _store: &std::sync::Arc<dereth_dat::RetailDatStore>,
        _stream: &mut crate::objects::ObjectStream,
        _world: Option<&mut crate::world_state::WorldState>,
    ) -> Result<(), dereth_world_data::landblock::WorldError> {
        self.counts.prepare_object_dispatch += 1;
        Ok(())
    }
    fn update_render_preferences(
        &mut self,
        _store: &dereth_dat::RetailDatStore,
        _world: Option<&mut crate::world_state::WorldState>,
    ) -> Result<crate::frame_events::RenderPrefWork, dereth_world_data::landblock::WorldError> {
        self.counts.update_render_preferences += 1;
        Ok(crate::frame_events::RenderPrefWork::default())
    }
    fn set_world_view_state(&mut self, hidden: bool, _view_distance: Option<f32>) {
        self.world_hidden = hidden;
    }

    fn scene<'a>(
        &'a self,
        _world: Option<&'a crate::world_state::WorldState>,
    ) -> Option<Box<dyn Scene + 'a>> {
        None
    }
    fn scene_mut<'a>(
        &'a mut self,
        _world: Option<&'a mut crate::world_state::WorldState>,
    ) -> Option<Box<dyn SceneMut + 'a>> {
        None
    }
}
