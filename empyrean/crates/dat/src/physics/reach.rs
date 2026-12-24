//! How far models reach from where they stand: for a caller that draws what another program names
//! and wants nothing larger than it expects. Each file is read, measured and let go, so that naming
//! every model in the files keeps none of them.

use dereth_assets::{GfxObj, Setup};
use dereth_primitives::Vec3;

use crate::DatManager;

/// One part of a setup: its model, how far its origin lies from the setup's own as the setup rests,
/// in meters, and how many times its model's own size it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartPlace {
    pub model: u32,
    pub out: f32,
    pub scale: f32,
}

/// The placement a setup rests in, by the number the files give it; [`FIRST`] for one without it.
const RESTING: u32 = 0x65;
const FIRST: u32 = 0;

fn length(v: Vec3) -> f32 {
    (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}

/// The parts of the setup `id`, in their order; none when the files have no such setup.
#[must_use]
pub fn part_places(dats: &DatManager, id: u32) -> Option<Vec<PartPlace>> {
    let setup = dats.portal_dat().unpack_uncached::<Setup>(id)?;
    let resting = [RESTING, FIRST]
        .iter()
        .find_map(|p| setup.placement_frames.get(p))
        .or_else(|| setup.placement_frames.values().next());
    Some(
        setup
            .parts
            .iter()
            .enumerate()
            .map(|(i, model)| PartPlace {
                model: model.0,
                out: resting
                    .and_then(|p| p.frames.get(i))
                    .map_or(0.0, |f| length(f.origin)),
                scale: setup
                    .default_scale
                    .as_ref()
                    .and_then(|s| s.get(i))
                    .map_or(1.0, |s| s.x.abs().max(s.y.abs()).max(s.z.abs())),
            })
            .collect(),
    )
}

/// How far the farthest vertex of the model `id` lies from its origin, in meters; none when the
/// files have no such model.
#[must_use]
pub fn model_reach(dats: &DatManager, id: u32) -> Option<f32> {
    let model = dats.portal_dat().unpack_uncached::<GfxObj>(id)?;
    Some(
        model
            .vertex_array
            .vertices
            .iter()
            .map(|v| length(v.position))
            .fold(0.0, f32::max),
    )
}
