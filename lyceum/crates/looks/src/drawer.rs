//! Pictures of models and dressed bodies, drawn off screen as the client draws a preview, on a
//! device of their own.
//!
//! A picture is a model at its resting placement, lit by one light, seen from the south-west
//! and a little above, framed to its bounding box, on black or another color. It is drawn at
//! twice its size and halved, so its edges are smooth. A body that is looked at
//! ([`Drawer::stand`]) turns about its own upright and moves by its motion table; it stays as
//! it is while pictures of others are drawn.

use std::sync::Arc;

use dereth_animation::data::AnimAssets as _;
use dereth_animation::parts::ObjDesc;
use dereth_animation::table::MotionTable;
use dereth_dat::RetailDatStore;
use dereth_primitives::{DataId, TextureData, TextureFormat, Vec3};
use dereth_render::camera::Viewport;
use dereth_render::device::{Backend, DeviceConfig, Gpu};
use dereth_scene::preview::PreviewSpace;
use dereth_world_data::anim_assets::DatAnimAssets;

use crate::artist::ABOVE;
use crate::dress::Body;
use crate::motions::{Ask, Stands};

/// The camera's yaw (degrees, counter-clockwise from north).
const YAW: f32 = 35.0;

/// The pictures' field of view, in radians, and their light: its strength and its direction.
pub const FOV: f32 = 0.6;
pub const LIGHT: f32 = 2.0;
pub const LIGHT_DIRECTION: Vec3 = Vec3::new(0.3, 1.9, 0.65);

/// After so many pictures what was read for them is let go of: a list of every model there is would
/// keep every model on the card.
const MANY: u32 = 512;

/// How long a body that is built again has, in seconds, to come to how it stood, and in what steps.
const SETTLES: f64 = 4.0;
const STEP: f64 = 0.1;

/// The most a view is high or wide, in pixels, before it is drawn twice as large.
const MOST: u32 = 2048;

/// What draws the pictures of one set of files.
pub struct Drawer {
    gpu: Gpu,
    store: Arc<RetailDatStore>,
    assets: Arc<DatAnimAssets>,
    pictures: PreviewSpace,
    drawn: u32,
    /// The body that is looked at, in a space of its own; and where it is framed: the point looked
    /// at and the reach.
    stage: PreviewSpace,
    stands: Option<(Body, Vec3, f32)>,
    /// The heading it is turned to, in degrees, and whether it stands there as it does from the
    /// first: no time went by for it, and nothing else was asked of it.
    heading: f32,
    first: bool,
}

impl std::fmt::Debug for Drawer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawer")
            .field("backend", &self.gpu.backend())
            .field("drawn", &self.drawn)
            .field("stands", &self.stands)
            .finish_non_exhaustive()
    }
}

/// A space lit and seen as every picture is.
fn space(assets: &Arc<DatAnimAssets>) -> PreviewSpace {
    let mut space = PreviewSpace::new(Arc::clone(assets));
    space.set_light(
        dereth_world_render::lighting::LightType::Directional,
        LIGHT,
        LIGHT_DIRECTION,
    );
    space.mode.set_fov(FOV);
    space
}

impl Drawer {
    /// What draws `store`'s models, on a device of `backend` of the machine's own graphics card
    /// that begins with room for a picture of `side` pixels.
    ///
    /// # Errors
    /// The device will not open.
    pub fn open(store: Arc<RetailDatStore>, backend: Backend, side: u32) -> Result<Self, String> {
        let cfg = DeviceConfig {
            width: side * 2,
            height: side * 2,
            force_software: false,
            ..DeviceConfig::default()
        };
        let gpu = Gpu::new_on(backend, None, &cfg).map_err(|e| format!("pictures: {e}"))?;
        let assets = Arc::new(DatAnimAssets::new(Arc::clone(&store)));
        Ok(Self {
            gpu,
            pictures: space(&assets),
            stage: space(&assets),
            store,
            assets,
            drawn: 0,
            stands: None,
            heading: 0.0,
            first: false,
        })
    }

    /// The same, whose pictures have the color `ground` where nothing is.
    #[must_use]
    pub fn on(mut self, ground: [u8; 3]) -> Self {
        self.gpu.set_ground(ground);
        self
    }

    /// Goes to the models of other files. Nothing stands there until it is told to.
    pub fn turn_to(&mut self, store: &Arc<RetailDatStore>) {
        self.store = Arc::clone(store);
        self.assets = Arc::new(DatAnimAssets::new(Arc::clone(store)));
        (self.pictures, self.stage) = (space(&self.assets), space(&self.assets));
        (self.drawn, self.stands) = (0, None);
    }

    /// A picture of model `id`, `side` pixels square; `None` for one that will not load.
    ///
    /// # Errors
    /// The device's own.
    pub fn model(&mut self, id: DataId, side: u32) -> Result<Option<TextureData>, String> {
        self.pictures.remove_all_objects();
        let added = self.pictures.add_model(&self.store, &mut self.gpu, id);
        self.picture(added.map_err(|e| e.to_string())?, None, side)
    }

    /// The same of `setup` dressed in `objdesc`.
    ///
    /// # Errors
    /// The device's own.
    pub fn dressed(
        &mut self,
        setup: DataId,
        objdesc: &ObjDesc,
        side: u32,
    ) -> Result<Option<TextureData>, String> {
        let added = self.add(setup, objdesc)?;
        self.picture(added, None, side)
    }

    /// A picture of `body` as it stands from the first, turned to `heading` (degrees), with the
    /// smoke or the fire it gives off; `None` for one that will not load.
    ///
    /// # Errors
    /// The device's own.
    pub fn small(
        &mut self,
        body: &Body,
        heading: f32,
        side: u32,
    ) -> Result<Option<TextureData>, String> {
        let added = self.add(body.setup, &body.objdesc)?;
        self.picture(added, Some(heading), side)
    }

    /// Puts `setup`, or a model that is a part of one, dressed in `objdesc` where pictures are drawn, in place of what was there.
    fn add(&mut self, setup: DataId, objdesc: &ObjDesc) -> Result<Option<usize>, String> {
        self.pictures.remove_all_objects();
        let (store, gpu) = (&self.store, &mut self.gpu);
        let added = self
            .pictures
            .add_model_dressed(store, gpu, setup, Some(objdesc));
        added.map_err(|e| e.to_string())
    }

    /// Draws the object at `added` and reads the picture back: as it was put there, or `turned` to
    /// a heading and with what it gives off.
    fn picture(
        &mut self,
        added: Option<usize>,
        turned: Option<f32>,
        side: u32,
    ) -> Result<Option<TextureData>, String> {
        let Some(i) = added else {
            return Ok(None);
        };
        let object = self.pictures.object(i).ok_or("no object")?;
        let bb = object.seen_box(&self.store);
        let bb = bb.unwrap_or_else(|| object.bounding_box(&self.store));
        let mut center = Vec3::new(
            (bb.min.x + bb.max.x) * 0.5,
            (bb.min.y + bb.max.y) * 0.5,
            (bb.min.z + bb.max.z) * 0.5,
        );
        if let Some(heading) = turned {
            self.pictures.set_heading(i, heading);
            stir(&mut self.pictures, &mut self.gpu)?;
            // Its middle goes around its origin with it.
            let (sin, cos) = dereth_primitives::num::math::sin_cosf(heading.to_radians());
            let (x, y) = (center.x, center.y);
            (center.x, center.y) = (x * cos + y * sin, y * cos - x * sin);
        }
        let radius = Vec3::new(
            bb.max.x - bb.min.x,
            bb.max.y - bb.min.y,
            bb.max.z - bb.min.z,
        )
        .magnitude()
        .max(0.1)
            * 0.5;
        let fov = self.pictures.mode.fov_radians;
        self.pictures.mode.view_frame = camera(center, radius, fov, 1.0, ABOVE);
        let picture = shot(&mut self.gpu, &self.pictures, [side, side])?;
        self.drawn += 1;
        if self.drawn.is_multiple_of(MANY) {
            self.pictures = space(&self.assets);
        }
        Ok(Some(picture))
    }

    /// Has `body` stand where one is looked at, turned to `heading` (degrees), in place of what stood
    /// there. One that moves by the same table goes on as the other did. Whether it could be built.
    ///
    /// # Errors
    /// The device's own.
    pub fn stand(&mut self, body: &Body, heading: f32) -> Result<bool, String> {
        #[allow(clippy::float_cmp)] // it was turned or it wasn't
        let turned = self.heading != heading;
        self.heading = heading;
        // What was given off stays where it was as the body turns: with no time for it to go by,
        // the body is put there anew.
        let stays = turned && self.first && self.stage.particle_counts().0 > 0;
        if !stays && self.stands.as_ref().is_some_and(|s| s.0 == *body) {
            self.stage.set_heading(0, heading);
            return Ok(true);
        }
        let before = self.stands.take();
        let went_on = self.stands_as();
        // Nothing of the last look is kept: shades and colors are tried by the dozen.
        self.stage = space(&self.assets);
        let store = &self.store;
        let added =
            self.stage
                .add_object_dressed(store, &mut self.gpu, body.setup, Some(&body.objdesc));
        let Some(i) = added.map_err(|e| e.to_string())? else {
            return Ok(false);
        };
        self.stage.set_scale(i, body.scale);
        self.stage.set_heading(i, heading);
        let bb = self.stage.object(i).map(|o| o.bounding_box(store));
        let bb = bb.ok_or("no object")?;
        let (center, reach) = framing(bb.min, bb.max);
        if let Some(m) = body.motions {
            self.stage.set_motion_table(i, m);
        }
        let same = before.is_some_and(|b| b.0.motions == body.motions);
        self.stands = Some((body.clone(), center, reach));
        let rests = self.stands_as();
        self.first = true;
        match went_on.filter(|w| same && rests.is_some_and(|r| r != *w)) {
            Some(on) => {
                self.first = false;
                self.stage.play_motions(i, &[on.stance, on.motion]);
                let mut left = SETTLES;
                while left > 0.0 {
                    self.stage.use_time(STEP);
                    left -= STEP;
                }
            }
            None => stir(&mut self.stage, &mut self.gpu)?,
        }
        let up = self.stage.bring_up_particles(&mut self.gpu);
        up.map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Asks the body for something. Whether it has a way to it.
    pub fn ask(&mut self, ask: &Ask) -> bool {
        self.first = matches!(ask, Ask::Rest);
        let table = self.stands.as_ref().and_then(|s| s.0.motions);
        let done = match (ask, table) {
            (_, None) => false,
            (Ask::Rest, Some(table)) => self.stage.set_motion_table(0, table),
            (Ask::Do(motions), Some(_)) => self.stage.play_motions(0, motions),
        };
        self.stage.use_time(0.0);
        done
    }

    /// Lets the body go on for `seconds`.
    ///
    /// # Errors
    /// The device's own.
    pub fn go_on(&mut self, seconds: f64) -> Result<(), String> {
        self.first = false;
        self.stage.use_time(seconds);
        let up = self.stage.bring_up_particles(&mut self.gpu);
        up.map_err(|e| e.to_string())
    }

    /// How the body stands; `None` for none, and for one with no motion table.
    #[must_use]
    pub fn stands_as(&self) -> Option<Stands> {
        self.stage.object(0).and_then(|o| Stands::of(&o.body))
    }

    /// The table the body moves by.
    #[must_use]
    pub fn motions(&self) -> Option<MotionTable> {
        let id = self.stands.as_ref()?.0.motions?;
        self.assets.motion_table(id).map(MotionTable::new)
    }

    /// The body as it is seen with the camera's pitch `pitch` (degrees), `nearer` times nearer than
    /// all of it is framed, `size` pixels wide and high; `None` while nothing stands there.
    ///
    /// # Errors
    /// The device's own.
    pub fn view(
        &mut self,
        pitch: f32,
        nearer: f32,
        size: [u32; 2],
    ) -> Result<Option<TextureData>, String> {
        let Some((_, center, reach)) = &self.stands else {
            return Ok(None);
        };
        // A view that is higher than it is wide shows as much to its sides as one that is square.
        let [w, h] = size.map(|s| s.clamp(1, MOST));
        #[allow(clippy::cast_precision_loss)] // a picture's sides
        let narrow = (h as f32 / w as f32).max(1.0);
        self.stage.use_time(0.0);
        self.stage.mode.view_frame = camera(*center, *reach * narrow, FOV, nearer, pitch);
        shot(&mut self.gpu, &self.stage, [w, h]).map(Some)
    }
}

/// Has what is in `space` stand as it does from the first. No time goes by for it, unless it gives
/// something off, as smoke or fire: some are of nothing else, and that takes a while to be there.
fn stir(space: &mut PreviewSpace, gpu: &mut Gpu) -> Result<(), String> {
    space.use_time(0.0);
    if space.particle_counts().0 == 0 {
        return Ok(());
    }
    let mut left = SETTLES;
    while left > 0.0 {
        space.use_time(STEP);
        left -= STEP;
    }
    space.bring_up_particles(gpu).map_err(|e| e.to_string())
}

/// Draws `space` twice `size` large and reads it back at half that.
fn shot(gpu: &mut Gpu, space: &PreviewSpace, size: [u32; 2]) -> Result<TextureData, String> {
    let [width, height] = size.map(|s| s * 2);
    let (w, h) = gpu.target_size();
    if w < width || h < height {
        let resized = gpu.resize(w.max(width), h.max(height));
        resized.map_err(|e| e.to_string())?;
    }
    gpu.begin_frame().map_err(|e| e.to_string())?;
    let drawn = space.draw(
        gpu,
        Viewport {
            x: 0,
            y: 0,
            width,
            height,
        },
        None,
        space.mode.fov_radians,
    );
    gpu.end_frame().map_err(|e| e.to_string())?;
    drawn.map_err(|e| e.to_string())?;
    let image = gpu.capture().map_err(|e| e.to_string())?;
    Ok(halve(&image.bgra, image.width, [width, height]))
}

/// The camera a picture is seen from: from the south-east, looking at `center` with the pitch
/// `pitch` (degrees; from above when it is less than nothing), far enough that a ball of `radius`
/// about it fills a field of view `fov` high, and then `nearer` times nearer.
#[must_use]
pub fn camera(
    center: Vec3,
    radius: f32,
    fov: f32,
    nearer: f32,
    pitch: f32,
) -> dereth_primitives::Frame {
    let distance = radius / dereth_primitives::num::math::sinf(fov * 0.5) * 1.05 / nearer.max(0.01);
    let look = dereth_client_runtime::camera::FreeCamera::new(
        Vec3::ZERO,
        YAW.to_radians(),
        pitch.to_radians(),
    );
    let f = look.forward();
    let eye = Vec3::new(
        center.x - f.x * distance,
        center.y - f.y * distance,
        center.z - f.z * distance,
    );
    dereth_client_runtime::camera::FreeCamera::new(eye, YAW.to_radians(), pitch.to_radians())
        .frame()
}

/// Where a body of box `(min, max)` is looked at as it turns about its own upright: a point on that
/// upright halfway up the box, and how far about it the view reaches: half its height or how far
/// it reaches from its upright at any turn, whichever is more, and a margin.
#[must_use]
pub fn framing(min: Vec3, max: Vec3) -> (Vec3, f32) {
    const MARGIN: f32 = 1.1;
    let across = dereth_primitives::num::math::hypotf(
        min.x.abs().max(max.x.abs()),
        min.y.abs().max(max.y.abs()),
    );
    let half = (max.z - min.z) * 0.5;
    (
        Vec3::new(0.0, 0.0, (min.z + max.z) * 0.5),
        (across.max(half) * MARGIN).max(0.1),
    )
}

/// The first `size` pixels of `bgra`, whose rows are `across` long, at half their size, each pixel
/// the mean of four, opaque.
fn halve(bgra: &[u8], across: u32, [w, h]: [u32; 2]) -> TextureData {
    let (hw, hh) = (w / 2, h / 2);
    let mut out = Vec::with_capacity((hw * hh * 4) as usize);
    for y in 0..hh {
        for x in 0..hw {
            let mut sum = [0u32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = (((y * 2 + dy) * across + x * 2 + dx) * 4) as usize;
                for (c, s) in sum.iter_mut().enumerate() {
                    *s += u32::from(bgra.get(i + c).copied().unwrap_or(0));
                }
            }
            for s in sum {
                out.push(u8::try_from(s / 4).unwrap_or(255));
            }
            out.push(255);
        }
    }
    TextureData {
        width: hw,
        height: hh,
        format: TextureFormat::Bgra8,
        levels: vec![out],
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how pictures of models are made smaller)
    use dereth_primitives::frame::globaltolocal;
    use dereth_primitives::num::math::sin_cosf;

    use super::*;
    use crate::artist::{drag, FRONT, STEEP};

    /// Where the camera of a body at `heading` and `pitch` has a point that is `near` to it when the
    /// body is as it stands at first: to the right, and up.
    fn seen(near: Vec3, (heading, pitch): (f32, f32)) -> [f32; 2] {
        let (sin, cos) = sin_cosf((heading - FRONT).to_radians());
        let there = Vec3::new(
            near.x * cos + near.y * sin,
            near.y * cos - near.x * sin,
            near.z,
        );
        let at = globaltolocal(&camera(Vec3::ZERO, 1.0, FOV, 1.0, pitch), there);
        [at.x, at.z]
    }

    #[test]
    fn what_is_near_goes_where_the_pointer_is_drawn() {
        let first = (FRONT, ABOVE);
        let (sin, cos) = sin_cosf(YAW.to_radians());
        // The camera is south-east of it, its yaw being counter-clockwise.
        let near = Vec3::new(sin, -cos, 0.0);
        assert!(seen(near, first)[0].abs() < 0.001);
        let by = |delta| {
            let (was, now) = (seen(near, first), seen(near, drag(first, delta)));
            [now[0] - was[0], now[1] - was[1]]
        };
        // The pointer's way down is down.
        assert!(by([10.0, 0.0])[0] > 0.1 && by([-10.0, 0.0])[0] < -0.1);
        assert!(by([0.0, 10.0])[1] < -0.1 && by([0.0, -10.0])[1] > 0.1);
        // It goes around as often as one likes, and never over.
        assert_eq!(drag(first, [0.0, 1000.0]), (FRONT, -STEEP));
        assert_eq!(drag(first, [0.0, -1000.0]), (FRONT, STEEP));
        assert!((0.0..360.0).contains(&drag(first, [1000.0, 0.0]).0));
    }

    #[test]
    fn a_picture_is_the_corner_it_was_drawn_in_at_half_its_size() {
        // Three pixels across and two down, the picture being the first two of each row.
        let point = |v: u8| [v, 0, 100, 7];
        let rows = [[10, 20, 255], [30, 40, 255]];
        let all: Vec<u8> = rows.iter().flatten().flat_map(|v| point(*v)).collect();
        let t = halve(&all, 3, [2, 2]);
        assert_eq!((t.width, t.height), (1, 1));
        assert_eq!(t.levels[0], [25, 0, 100, 255]);
    }
}
