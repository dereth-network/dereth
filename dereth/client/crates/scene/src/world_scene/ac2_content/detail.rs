//! A converted world's surfaces under their own detail pictures: a building's or a room's surface
//! the world's surface detail names ([`dereth_assets::ac2_content::surface_detail`]) is detailed by
//! its own picture at its own tiling, laid on by a signed add, in place of its class's picture
//! multiplied over it. A placed object's surface the world names is detailed by its own picture
//! too, where the game details no object. It follows Environment Detail Textures as the class's
//! detail does: no detail of its own without the building class's. Every other surface is detailed
//! as the game details it.

use super::super::*;
use dereth_assets::ac2_content::surface_detail::SurfaceDetailEntry;

/// A surface's own detail, where the world names one (`entry`): its picture's texture key and
/// tiling, and the state that lays it on by a signed add. Without one, the state is the class
/// detail's own (`state` in `ctx` with the detail in stage 1).
pub(crate) fn own_detail(
    textures: &TextureStore<'_>,
    state: &RenderState,
    ctx: SurfaceContext,
    entry: Option<&SurfaceDetailEntry>,
) -> (Option<(dereth_render::TextureKey, f32)>, PipelineKey) {
    let own = entry.map(|e| {
        let (key, _) = combined_key(textures, Some(e.texture), None);
        (key, e.tiling[0])
    });
    let st = PipelineKey::state_from_surface(
        state,
        SurfaceContext {
            detail_in_stage1: true,
            detail_signed_add: own.is_some(),
            ..ctx
        },
    );
    (own, st.key)
}

/// The detail a subset is drawn with while `class` (the class's detail picture and tiling) is
/// installed: the surface's own (`own`, its picture's texture key and its tiling) with its
/// signed-add state `key_own` where the world names one and the picture is resident, else the
/// class's with `key_class`. No detail without the class's.
pub(crate) fn own_or_class_detail<'k>(
    gpu: &Gpu,
    class: Option<(TextureSlot, f32)>,
    own: Option<(dereth_render::TextureKey, f32)>,
    key_class: &'k PipelineKey,
    key_own: &'k PipelineKey,
) -> (Option<(TextureSlot, f32)>, &'k PipelineKey) {
    let Some(class) = class else {
        return (None, key_class);
    };
    match own.and_then(|(key, tiling)| Some((gpu.texture_slot_of(key)?, tiling))) {
        Some(own) => (Some(own), key_own),
        None => (Some(class), key_class),
    }
}

/// The detail a baked static's subset is drawn with while `class` (the building class's detail
/// picture and tiling) is installed: a building's shell's (`building`) as
/// [`own_or_class_detail`] has it. The game details no other object, so another object's subset
/// takes a detail only where the world names its surface: its own (`own`) with its signed-add
/// state `key_own`, while its picture is resident and the building class's detail is on; else it
/// is drawn without, by `key_class`'s plain draw.
pub(crate) fn static_detail<'k>(
    gpu: &Gpu,
    building: bool,
    class: Option<(TextureSlot, f32)>,
    own: Option<(dereth_render::TextureKey, f32)>,
    key_class: &'k PipelineKey,
    key_own: &'k PipelineKey,
) -> (Option<(TextureSlot, f32)>, &'k PipelineKey) {
    if building {
        return own_or_class_detail(gpu, class, own, key_class, key_own);
    }
    match (
        class,
        own.and_then(|(key, tiling)| Some((gpu.texture_slot_of(key)?, tiling))),
    ) {
        (Some(_), Some(own)) => (Some(own), key_own),
        _ => (None, key_class),
    }
}

impl SceneDraw {
    /// Upload the pictures the world's surface detail names, at the texture scale the object
    /// textures take, while the class details they take the place of are on (`on`).
    pub(crate) fn upload_surface_detail(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        on: bool,
    ) {
        let Some(record) = self.land.bake.surface_detail.clone().filter(|_| on) else {
            return;
        };
        let textures = TextureStore::with_environment_texture_detail(
            store,
            self.cfg.render.environment_texture_detail,
        );
        let pictures: std::collections::BTreeSet<_> =
            record.entries.iter().map(|e| e.texture).collect();
        for id in pictures {
            let (key, _) = combined_key(&textures, Some(id), None);
            let Ok(data) = textures.texture_data_shifted(id, false, None) else {
                continue;
            };
            let Ok(data) = dereth_render::texture::scale_surface(&data, self.land.bake.image_scale)
            else {
                continue;
            };
            if let Ok(slot) = gpu.upload_imgtex_keyed(key, &data) {
                self.surface_detail_textures.push(slot);
            }
        }
    }

    /// Release every picture [`Self::upload_surface_detail`] uploaded; how many.
    pub(crate) fn release_surface_detail(&mut self, gpu: &mut Gpu) -> u32 {
        let mut n = 0;
        for s in std::mem::take(&mut self.surface_detail_textures) {
            gpu.release_texture(s);
            n += 1;
        }
        n
    }
}
