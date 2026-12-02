//! An AC2 material as an AC1 surface: how AC2 makes it ready (its template, the instance's and a
//! look's modifiers), whether it is drawn with its picture, in a plain color or not at all, from
//! one side or both, cut out, blended or added to the scene; and the surface and image texture
//! that draw it so.

use std::collections::BTreeMap;

use auberean_assets::material::{
    Material, MaterialInstance, MaterialLayer, MaterialModifier, DIFFUSE_COLOR, DIFFUSE_MAP,
};
use auberean_world::look::PartLook;
use dereth_assets::Surface;
use dereth_primitives::DataId;

use crate::records::{NewIds, Pictures, Records};
use crate::source::Ac2;

/// The image category the converter's model pictures carry.
pub const MODEL_IMAGE_CATEGORY: u32 = 4;
/// A picture is drawn cut out when this share of its texels is clear, measured on its level this
/// many texels a side (the AC2 look's rule).
pub const CLEAR_SHARE: f64 = 0.25;
/// A picture AC2 tests by its alpha is drawn cut out when this share of its texels is clear: AC2
/// cuts away every clear texel of it, however few (a tree's leaves, a fifth of their picture).
pub const TESTED_CLEAR_SHARE: f64 = 0.01;
pub const CLEAR_SIZE: u32 = 128;
/// AC1's surface kinds.
pub const SURFACE_IMAGE: u32 = 2;
pub const SURFACE_CLIP_MAP: u32 = 4;
pub const SURFACE_SOLID: u32 = 1;
/// Blended by the picture's alpha.
pub const SURFACE_ALPHA: u32 = 0x100;
/// Added to what is drawn behind it: a glow.
pub const SURFACE_ADDITIVE: u32 = 0x1_0000;
/// How AC2 draws one material of a static's mesh, as the converter keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown {
    /// With picture list `list` (the list AC2 makes it ready with, the part's look's changes
    /// applied).
    Picture(u32),
    /// In a plain color: its diffuse stage has no picture, or one the install does not hold, and
    /// AC2 draws white there, times the material's color.
    Color([f32; 4]),
    /// Not at all: its color is clear, and AC2 blends by it.
    Clear,
}

impl Shown {
    /// The ways a material is drawn, as the tables name them.
    pub const OWN_PICTURE: &'static str = "its picture";
    pub const NO_PICTURE: &'static str = "a plain color: no picture in AC2";
    pub const MISSING: &'static str = "a plain color: its picture is not in the install";
    pub const UNREAD: &'static str = "a plain color: its picture's format is not converted";
    pub const CLEAR: &'static str = "not drawn: clear in AC2";
    pub const BLENDED: &'static str = "its picture, mostly clear, blended as AC2 blends it";
    pub const ADDED: &'static str = "its picture, added to the scene as AC2 adds it";

    /// The way and its values, ordered, to key the surfaces made by.
    pub fn key(self) -> (u8, u32, [u32; 4]) {
        match self {
            Self::Picture(l) => (0, l, [0; 4]),
            Self::Color(c) => (1, 0, c.map(f32::to_bits)),
            Self::Clear => (2, 0, [0; 4]),
        }
    }
}

/// A surface made for a material drawn one way: its id and whether it is drawn from both sides (a
/// cut-out picture, or a material AC2 does not cull; `None`: not drawn), the picture list, and how
/// it is drawn.
pub type Made = (Option<(DataId, bool)>, u32, &'static str);

/// What a surface is made once for: its AC2 material, how it is shown, whether it is drawn from
/// both sides, whether AC2 blends it by its alpha untested, whether that alpha is its picture's,
/// whether AC2 tests it, and whether AC2 adds it to the scene.
pub type MadeKey = (u32, (u8, u32, [u32; 4]), bool, bool, bool, bool, bool);

/// AC2's kind for a material a mesh names directly rather than through an instance.
pub const DIRECT_MATERIAL_KIND: u32 = 2;
/// The source blend that blends by the source's alpha.
pub const BLEND_SRC_ALPHA: u32 = 5;
/// The destination blend that keeps what is behind whole: what is drawn is added to it.
pub const BLEND_ONE: u32 = 2;

/// Whether AC2 adds a material made ready from `template` to what is drawn behind it (a glow, a
/// beam of light): the layer it draws first at its highest detail keeps the destination whole.
#[must_use]
pub fn adds(template: &Material) -> bool {
    drawn_layer(template).is_some_and(|l| l.dest_blend == BLEND_ONE)
}

/// A material's diffuse stage as AC2 makes it ready: the picture list it shows (0 for none) and
/// its color (red, green, blue, alpha). The template's first layer's first stage and its first
/// layer's color, then its own parameters, then each modifier's in order, a modifier's parameter
/// taken only where the template has one of its name, the last taken winning.
pub fn diffuse_stage(template: &Material, modifiers: &[MaterialModifier]) -> (u32, [f32; 4]) {
    let first = template.layers.first();
    let mut picture = first
        .and_then(|l| l.stages.first())
        .map_or(0, |s| s.texture.0);
    let mut color = first.map_or([1.0; 4], |l| {
        [l.diffuse.r, l.diffuse.g, l.diffuse.b, l.diffuse.a]
    });
    let named = |name: u32| {
        template
            .parameters
            .parameters
            .iter()
            .any(|p| p.name == name)
    };
    for p in std::iter::once(&template.parameters)
        .chain(modifiers)
        .flat_map(|m| &m.parameters)
    {
        if p.name == DIFFUSE_MAP && named(DIFFUSE_MAP) {
            if let Some(t) = p.texture() {
                picture = t.0;
            }
        } else if p.name == DIFFUSE_COLOR && named(DIFFUSE_COLOR) {
            if let Some(c) = p.color() {
                color = c;
            }
        }
    }
    (picture, color)
}

/// The name of a material parameter that is its detail picture (a picture list, `0x40...`).
pub const DETAIL_MAP: u32 = 3010;
/// The names of a material parameter that is its detail picture's scale across and down: a
/// waveform whose base is the scale.
pub const DETAIL_SCALE: [u32; 2] = [1041, 1042];
/// AC2's flat mid-gray detail picture, which changes nothing it is laid over.
pub const NULL_DETAIL: u32 = 0x4000_0068;
/// The field of a material parameter that writes a texture stage's picture: the parameter's
/// fields are each its kind, its data type, the layer and the stage.
pub const STAGE_TEXTURE_FIELD: u32 = 10;

/// A material's detail as AC2 makes it ready: its picture list and its scale across and down over
/// the diffuse picture, by the rule of [`diffuse_stage`] (the template's own parameters, then each
/// modifier's, a modifier's taken only where the template has one of its name). `None` for a
/// material with no detail picture, or only the flat one ([`NULL_DETAIL`]), and for one whose
/// template lays no detail picture into the layer AC2 draws ([`drawn_layer`]): AC2 draws such a
/// material without its detail, whatever picture its instance names.
pub fn detail_stage(
    template: &Material,
    modifiers: &[MaterialModifier],
) -> Option<(u32, [f32; 2])> {
    let drawn = drawn_layer_index(template)?;
    let laid = template.parameters.parameters.iter().any(|p| {
        p.name == DETAIL_MAP
            && p.fields.iter().any(|f| {
                f.words[0] == STAGE_TEXTURE_FIELD
                    && usize::try_from(f.words[2]).is_ok_and(|l| l == drawn)
            })
    });
    if !laid {
        return None;
    }
    let named = |name: u32| {
        template
            .parameters
            .parameters
            .iter()
            .any(|p| p.name == name)
    };
    // A waveform's base: its second word, after its kind.
    let base = |data: &[u8]| -> Option<f32> {
        data.get(4..8)
            .and_then(|b| b.try_into().ok())
            .map(f32::from_le_bytes)
            .filter(|v| v.is_finite() && *v > 0.0)
    };
    let (mut picture, mut scale) = (0u32, [1.0f32; 2]);
    for p in std::iter::once(&template.parameters)
        .chain(modifiers)
        .flat_map(|m| &m.parameters)
    {
        if !named(p.name) {
            continue;
        }
        if p.name == DETAIL_MAP {
            if let Some(t) = p.texture() {
                picture = t.0;
            }
        } else if let Some(k) = DETAIL_SCALE.iter().position(|&n| n == p.name) {
            if let Some(b) = base(&p.data) {
                scale[k] = b;
            }
        }
    }
    (picture != 0 && picture != NULL_DETAIL).then_some((picture, scale))
}

/// The detail material `mi` of a mesh of kind `mesh_kind` draws with as AC2 makes it ready with
/// `look`'s changes ([`made_ready`], [`detail_stage`]): its picture list and its scale across and
/// down. `None` where AC2 draws it without one, or the install lacks the instance or the template.
#[must_use]
pub fn detail_of(
    ac2: &Ac2,
    mi: u32,
    mesh_kind: u32,
    look: Option<&PartLook>,
) -> Option<(u32, [f32; 2])> {
    let (template, modifiers) = made_ready(ac2, mi, mesh_kind, look)?;
    detail_stage(&template, &modifiers)
}

/// Material `mi` of a mesh of kind `mesh_kind` as AC2 makes it ready with `look`'s changes: its
/// template (the look's when it gives one) and its modifiers, the instance's own then the look's.
/// `None` when the install lacks the instance or the template.
pub fn made_ready(
    ac2: &Ac2,
    mi: u32,
    mesh_kind: u32,
    look: Option<&PartLook>,
) -> Option<(Material, Vec<MaterialModifier>)> {
    let (own, kind, mut modifiers) = if mi >> 24 == 0x31 {
        let i = ac2.record::<MaterialInstance>(mi)?;
        (
            i.material.0,
            i.kind,
            i.modifiers.iter().map(|m| m.0).collect::<Vec<_>>(),
        )
    } else {
        (mi, DIRECT_MATERIAL_KIND, Vec::new())
    };
    let (template, extra) = look.map_or((None, Vec::new()), |l| {
        l.material(mesh_kind, kind, &mut |a| {
            (a.modifier.is_none() || ac2.record::<MaterialModifier>(a.modifier.0).is_some())
                && (a.template.is_none() || ac2.record::<Material>(a.template.0).is_some())
        })
    });
    modifiers.extend(extra.iter().map(|m| m.0));
    let template = ac2.record::<Material>(template.map_or(own, |t| t.0))?;
    let modifiers: Vec<MaterialModifier> =
        modifiers.iter().filter_map(|&m| ac2.record(m)).collect();
    Some((template, modifiers))
}

/// A layer's cull state the template's parameters write, and AC2's cull mode that draws both
/// faces.
pub const CULL_FIELD: u32 = 5;
pub const CULL_NONE: u32 = 1;

/// Whether AC2 draws a material made ready from `template` and `modifiers` from both sides: its
/// first layer's cull mode, then each parameter the template maps onto that layer's cull state
/// (the template's own, then each modifier's of a name the template has, the last winning), whose
/// value draws both sides when it is not zero.
pub fn two_sided(template: &Material, modifiers: &[MaterialModifier]) -> bool {
    let both = template.layers.first().is_some_and(|l| l.cull == CULL_NONE);
    layer_switch(template, modifiers, CULL_FIELD, both)
}

/// A switch of the first layer's state (`field`), from `initial` as the layer stores it: each
/// parameter the template maps onto it (the template's own, then each modifier's of a name the
/// template has, the last winning) turns it on when its value is not zero, else off.
pub fn layer_switch(
    template: &Material,
    modifiers: &[MaterialModifier],
    field: u32,
    initial: bool,
) -> bool {
    let mut on = initial;
    let maps = |name: u32| {
        template.parameters.parameters.iter().any(|p| {
            p.name == name
                && p.fields
                    .iter()
                    .any(|f| f.words[0] == field && f.words[2] == 0)
        })
    };
    for p in std::iter::once(&template.parameters)
        .chain(modifiers)
        .flat_map(|m| &m.parameters)
    {
        if maps(p.name) {
            if let Some(w) = p.data.get(..4).and_then(|d| <[u8; 4]>::try_from(d).ok()) {
                on = u32::from_le_bytes(w) != 0;
            }
        }
    }
    on
}

/// The first layer's alpha test switch the template's parameters write.
pub const ALPHA_TEST_FIELD: u32 = 8;

/// Whether AC2 tests a material made ready from `template` and `modifiers` by its alpha: its first
/// layer's alpha test, as the template's parameters switch it.
pub fn tests_alpha(template: &Material, modifiers: &[MaterialModifier]) -> bool {
    template
        .layers
        .first()
        .is_some_and(|l| layer_switch(template, modifiers, ALPHA_TEST_FIELD, l.alpha_test != 0))
}

/// Whether AC2 blends a material made ready from `template` and `modifiers` by its picture's alpha
/// rather than testing it: its first layer blends by the source's alpha, and its alpha test is off.
/// AC2 then draws every texel with some alpha, partly see-through.
pub fn blends_untested(template: &Material, modifiers: &[MaterialModifier]) -> bool {
    let Some(l) = template.layers.first() else {
        return false;
    };
    l.source_blend == BLEND_SRC_ALPHA
        && !layer_switch(template, modifiers, ALPHA_TEST_FIELD, l.alpha_test != 0)
}

/// A texture stage's operations and the arguments that read the stage's own texture.
pub const OP_DISABLE: u32 = 1;
pub const OP_SELECT_ARG1: u32 = 2;
pub const OP_SELECT_ARG2: u32 = 3;
/// The last of the operations that combine both arguments.
pub const OP_LAST_COMBINING: u32 = 26;
pub const ARG_TEXTURE: u32 = 2;
/// The bits of an argument that say what it reads; the rest change how.
pub const ARG_SELECT: u32 = 0x0F;

/// The device AC2 draws for at its highest material detail: shader-capable hardware, the high
/// detail flag and linear fog. A material keeps the layers whose required flags it has and whose
/// excluded flags it lacks.
pub const HIGH_DETAIL_DEVICE: u32 = 0x0020_0000 | 0x0004_0000 | 0x0008_0000;

/// The layer AC2 draws a material made ready from `template` with first at its highest detail
/// ([`HIGH_DETAIL_DEVICE`]): the first it keeps, else its first.
#[must_use]
pub fn drawn_layer(template: &Material) -> Option<&MaterialLayer> {
    template.layers.get(drawn_layer_index(template)?)
}

/// The place of [`drawn_layer`] among the template's layers.
fn drawn_layer_index(template: &Material) -> Option<usize> {
    let d = HIGH_DETAIL_DEVICE;
    template
        .layers
        .iter()
        .position(|l| l.flags_set & d == l.flags_set && l.flags_clear & d == 0)
        .or_else(|| (!template.layers.is_empty()).then_some(0))
}

/// Whether a layer's pixel program text takes its alpha from a texture: an instruction writing
/// the result's alpha reads a texture register's alpha (the diffuse map's, `mul r0.a, c4.a,
/// t1.a`), not the layer's color alone (`mov r0.a, c4.a`).
#[must_use]
pub fn program_alpha_from_texture(text: &[u8]) -> bool {
    String::from_utf8_lossy(text).lines().any(|line| {
        let code: String = line
            .split(';')
            .next()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        code.split_once("r0.a,").is_some_and(|(op, read)| {
            !op.contains(',')
                && read.split(',').any(|a| {
                    let a = a.trim_start_matches('-');
                    a.starts_with('t')
                        && a[1..].starts_with(|c: char| c.is_ascii_digit())
                        && (a.ends_with(".a") || !a.contains('.'))
                })
        })
    })
}

/// Whether the alpha AC2 draws a material made ready from `template` with is its diffuse
/// picture's, in the layer it draws ([`drawn_layer`]): a pixel program's alpha read from a texture
/// ([`program_alpha_from_texture`]); else the layer's first stage's alpha operation reading the
/// stage's texture. One whose alpha is the lit color's (the barrels', whose pictures keep their
/// gloss in their alpha) draws every texel of the picture whole, however clear the picture's
/// alpha; a tree's leaves, whose simplest layer takes the lit color's alpha but whose drawn layer
/// takes the leaf picture's, are cut out by it. A stage of an operation not known here is taken
/// to read it.
pub fn alpha_from_picture(template: &Material) -> bool {
    let Some(l) = drawn_layer(template) else {
        return true;
    };
    if !l.pixel_shader.is_empty() {
        return program_alpha_from_texture(&l.pixel_shader);
    }
    let Some(s) = l.stages.first() else {
        return true;
    };
    let reads = |arg: u32| arg & ARG_SELECT == ARG_TEXTURE;
    match s.alpha_op {
        OP_DISABLE => false,
        OP_SELECT_ARG1 => reads(s.alpha_arg1),
        OP_SELECT_ARG2 => reads(s.alpha_arg2),
        op if op <= OP_LAST_COMBINING && op > OP_SELECT_ARG2 => {
            reads(s.alpha_arg1) || reads(s.alpha_arg2)
        }
        _ => true,
    }
}

/// How a material made ready from `template` and `modifiers` is drawn: not at all when its color
/// is clear and it blends by its alpha; in its color when its diffuse stage shows no picture; else
/// with its picture.
pub fn shown_by(template: &Material, modifiers: &[MaterialModifier]) -> Shown {
    let (picture, color) = diffuse_stage(template, modifiers);
    let blends = template
        .layers
        .iter()
        .any(|l| l.source_blend == BLEND_SRC_ALPHA);
    if blends && color[3] <= 0.0 {
        Shown::Clear
    } else if picture & 0x000F_FFFF == 0 {
        Shown::Color(color)
    } else {
        Shown::Picture(picture)
    }
}

/// The greatest side a picture list with levels `levels` (width, height) is taken at, for at most
/// `limit`: `limit` when a level fits it, else its smallest level's (a picture stored at one size
/// only, larger than the limit); `None` when it has no level.
pub fn taken_at(levels: &[(u32, u32)], limit: u32) -> Option<u32> {
    let sides = levels.iter().map(|(w, h)| *w.max(h));
    if sides.clone().any(|s| s <= limit) {
        Some(limit)
    } else {
        sides.min()
    }
}

/// An AC1 surface in a plain color, red, green, blue from 0 to 1.
pub fn plain(color: [f32; 4]) -> Surface {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let c = |v: f32| u32::from((v.clamp(0.0, 1.0) * 255.0).round() as u8);
    Surface {
        surface_type: SURFACE_SOLID,
        orig_texture_id: None,
        orig_palette_id: None,
        color_value: Some(0xFF00_0000 | c(color[0]) << 16 | c(color[1]) << 8 | c(color[2])),
        translucency: 0.0,
        luminosity: 0.0,
        diffuse: 1.0,
    }
}

/// The surface material `mi` of a mesh of kind `mesh_kind` draws with as AC2 makes it ready with
/// `look`'s changes: its diffuse picture at AC2's own size (when mostly clear and AC2 takes its
/// alpha from it, blended where AC2 blends it by its alpha, else cut out), or a plain color where
/// AC2 shows none; `None` where AC2 draws it clear. Also how it is drawn, and the picture list.
#[allow(clippy::too_many_arguments)]
pub fn surface_of(
    ac2: &Ac2,
    mi: u32,
    mesh_kind: u32,
    look: Option<&PartLook>,
    pictures: &mut Pictures,
    ids: &mut dyn NewIds,
    out: &mut Records,
    made: &mut BTreeMap<MadeKey, Made>,
) -> Result<Made, String> {
    let ready = made_ready(ac2, mi, mesh_kind, look);
    let how = ready
        .as_ref()
        .map_or(Shown::Color([1.0; 4]), |(t, m)| shown_by(t, m));
    let both = ready.as_ref().is_some_and(|(t, m)| two_sided(t, m));
    let blends = ready.as_ref().is_some_and(|(t, m)| blends_untested(t, m));
    let alpha = ready.as_ref().is_none_or(|(t, _)| alpha_from_picture(t));
    let tested = ready.as_ref().is_some_and(|(t, m)| tests_alpha(t, m));
    let added = ready.as_ref().is_some_and(|(t, _)| adds(t));
    let key = (mi, how.key(), both, blends, alpha, tested, added);
    if let Some(s) = made.get(&key) {
        return Ok(*s);
    }
    let list = if let Shown::Picture(l) = how { l } else { 0 };
    let levels = ac2.levels(list);
    let readable = matches!(how, Shown::Picture(_))
        && !levels.is_empty()
        && ac2.largest_picture(list).is_some();
    let mut way = match how {
        Shown::Clear => Shown::CLEAR,
        Shown::Color(_) => Shown::NO_PICTURE,
        Shown::Picture(_) if levels.is_empty() => Shown::MISSING,
        Shown::Picture(_) if !readable => Shown::UNREAD,
        Shown::Picture(_) => Shown::OWN_PICTURE,
    };
    let (surface, cut) = match how {
        Shown::Clear => {
            made.insert(key, (None, list, way));
            return Ok((None, list, way));
        }
        Shown::Picture(_) if readable => {
            // A picture whose alpha AC2 does not draw with is drawn whole, however clear; one AC2
            // tests by it is cut out wherever it is clear.
            let share = if tested && !blends {
                TESTED_CLEAR_SHARE
            } else {
                CLEAR_SHARE
            };
            let cut = alpha
                && taken_at(&levels, CLEAR_SIZE)
                    .and_then(|s| ac2.picture(list, s))
                    .is_some_and(|p| p.clear_share() >= share);
            let (tex, _) = pictures.texture(ac2, list, MODEL_IMAGE_CATEGORY, ids, out)?;
            // A mostly clear picture AC2 blends is blended here too: cut out at AC1's alpha
            // reference, its partly clear texels (a sail's canvas) would be thrown away.
            if cut && blends && way == Shown::OWN_PICTURE {
                way = Shown::BLENDED;
            }
            // One AC2 adds to the scene is added here too, whatever its alpha: drawn whole, its
            // dark texels would be a dark shape where AC2 shows a glow.
            if added {
                way = Shown::ADDED;
            }
            let cut = cut && !added;
            (
                Surface {
                    surface_type: match (added, cut, blends) {
                        (true, _, _) => SURFACE_IMAGE | SURFACE_ALPHA | SURFACE_ADDITIVE,
                        (false, true, true) => SURFACE_IMAGE | SURFACE_ALPHA,
                        (false, true, false) => SURFACE_CLIP_MAP,
                        (false, false, _) => SURFACE_IMAGE,
                    },
                    orig_texture_id: Some(tex),
                    orig_palette_id: Some(DataId(0)),
                    color_value: None,
                    translucency: 0.0,
                    luminosity: 0.0,
                    diffuse: 1.0,
                },
                cut,
            )
        }
        Shown::Color(c) => (plain(c), false),
        // AC2 draws white where it cannot load the picture.
        Shown::Picture(_) => (plain([1.0; 4]), false),
    };
    let id = ids.next_for(
        0x08,
        &format!(
            "surface {mi:08X} {:?} {both} {blends}{}{}{}",
            how.key(),
            if alpha { "" } else { " vertex alpha" },
            if tested { " tested" } else { "" },
            if added { " added" } else { "" }
        ),
    );
    out.add(id, surface.encode());
    // A cut-out picture is drawn from each side, as is a material AC2 draws without culling.
    let sides = cut || both;
    made.insert(key, (Some((id, sides)), list, way));
    Ok((Some((id, sides)), list, way))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: an AC2 material as an AC1 surface)
    use super::*;

    fn parameter(
        name: u32,
        data_type: u32,
        data: Vec<u8>,
    ) -> auberean_assets::material::MaterialParameter {
        auberean_assets::material::MaterialParameter {
            name,
            data_type,
            data,
            fields: Vec::new(),
        }
    }

    fn picture(name: u32, list: u32) -> auberean_assets::material::MaterialParameter {
        parameter(
            name,
            auberean_assets::material::TEXTURE_DATA,
            list.to_le_bytes().to_vec(),
        )
    }

    fn color(c: [f32; 4]) -> auberean_assets::material::MaterialParameter {
        parameter(
            DIFFUSE_COLOR,
            auberean_assets::material::COLOR_DATA,
            c.iter().flat_map(|f| f.to_le_bytes()).collect(),
        )
    }

    fn modifier(parameters: Vec<auberean_assets::material::MaterialParameter>) -> MaterialModifier {
        MaterialModifier { id: 0, parameters }
    }

    /// A template as AC2's statics' are: an empty diffuse picture and white, blended by alpha.
    fn template() -> Material {
        let layer = auberean_assets::material::MaterialLayer {
            source_blend: BLEND_SRC_ALPHA,
            stages: vec![auberean_assets::material::TextureStage::default()],
            diffuse: auberean_primitives::Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            ..Default::default()
        };
        Material {
            parameters: modifier(vec![picture(DIFFUSE_MAP, 0x4000_0000), color([1.0; 4])]),
            layers: vec![layer],
            sort_mode: 1,
        }
    }

    /// A layer-state parameter `name` the template maps onto its first layer's cull state.
    fn cull_parameter(name: u32, on: u32) -> auberean_assets::material::MaterialParameter {
        auberean_assets::material::MaterialParameter {
            name,
            data_type: 4000,
            data: on.to_le_bytes().to_vec(),
            fields: vec![auberean_assets::material::ParameterField {
                words: [CULL_FIELD, 4000, 0, 0],
            }],
        }
    }

    #[test]
    fn a_material_is_drawn_from_both_sides_as_its_cull_parameter_says_the_last_one_winning() {
        // The tent's: its layer culls (2), and the template's parameter 4003 turns that off.
        let mut t = template();
        t.layers[0].cull = 2;
        assert!(!two_sided(&t, &[]), "its layer culls");
        t.parameters.parameters.push(cull_parameter(4003, 1));
        assert!(two_sided(&t, &[]), "the template's own parameter");
        let off = modifier(vec![parameter(4003, 4000, 0u32.to_le_bytes().to_vec())]);
        let on = modifier(vec![parameter(4003, 4000, 1u32.to_le_bytes().to_vec())]);
        assert!(
            !two_sided(&t, &[on.clone(), off.clone()]),
            "the last modifier's"
        );
        assert!(two_sided(&t, &[off, on]));
        // A modifier's parameter of a name the template does not map onto the cull state does
        // nothing; a layer that does not cull is drawn from both sides.
        let mut plain = template();
        plain.layers[0].cull = 2;
        let stray = modifier(vec![parameter(4003, 4000, 1u32.to_le_bytes().to_vec())]);
        assert!(!two_sided(&plain, &[stray]));
        plain.layers[0].cull = CULL_NONE;
        assert!(two_sided(&plain, &[]));
    }

    #[test]
    fn a_material_blended_by_its_alpha_is_blended_unless_its_alpha_test_is_switched_on() {
        // The template blends by the source's alpha and tests nothing: AC2 blends it.
        let mut t = template();
        assert!(blends_untested(&t, &[]));
        // A parameter the template maps onto the alpha test turns it on, the last one winning.
        let mut test = cull_parameter(4010, 1);
        test.fields[0].words[0] = ALPHA_TEST_FIELD;
        t.parameters.parameters.push(test);
        assert!(!blends_untested(&t, &[]));
        let off = modifier(vec![parameter(4010, 4000, 0u32.to_le_bytes().to_vec())]);
        assert!(blends_untested(&t, &[off]));
        // A layer that tests alpha itself, or does not blend by it, is not blended.
        let mut tested = template();
        tested.layers[0].alpha_test = 1;
        assert!(!blends_untested(&tested, &[]));
        let mut opaque = template();
        opaque.layers[0].source_blend = 2;
        assert!(!blends_untested(&opaque, &[]));
    }

    #[test]
    fn a_materials_alpha_is_its_pictures_only_where_its_first_stage_reads_the_texture() {
        let with = |op: u32, arg1: u32, arg2: u32| {
            let mut t = template();
            let s = &mut t.layers[0].stages[0];
            (s.alpha_op, s.alpha_arg1, s.alpha_arg2) = (op, arg1, arg2);
            alpha_from_picture(&t)
        };
        // The barrels': the lit color's alpha (the second argument).
        assert!(!with(OP_SELECT_ARG2, ARG_TEXTURE, 0));
        assert!(with(OP_SELECT_ARG1, ARG_TEXTURE, 0));
        assert!(!with(OP_SELECT_ARG1, 0, ARG_TEXTURE));
        // Replicated or complemented, the texture is still what it reads.
        assert!(with(OP_SELECT_ARG2, 0, ARG_TEXTURE | 0x20));
        // A modulation reads it through either argument.
        assert!(with(4, 0, ARG_TEXTURE));
        assert!(!with(4, 0, 3));
        assert!(!with(OP_DISABLE, ARG_TEXTURE, 0));
        // A stage of no known operation, or none at all, keeps the picture's alpha.
        assert!(with(0, 0, 0));
        let mut bare = template();
        bare.layers[0].stages.clear();
        assert!(alpha_from_picture(&bare));
    }

    #[test]
    fn the_layer_drawn_at_high_detail_says_where_a_materials_alpha_comes_from() {
        // A tree's leaves: the simplest layer takes the lit color's alpha, the high-detail one's
        // program the leaf picture's.
        let mut t = template();
        t.layers[0].flags_set = 0x0011_0000;
        t.layers[0].stages[0].alpha_op = OP_SELECT_ARG2;
        let mut high = t.layers[0].clone();
        high.flags_set = 0x0024_0000;
        high.pixel_shader = b"ps.1.1
 tex t1 ; diffuse
+mul r0.a, c4.a, t1.a ; alpha
"
        .to_vec();
        t.layers.push(high.clone());
        assert!(std::ptr::eq(drawn_layer(&t).unwrap(), &t.layers[1]));
        assert!(alpha_from_picture(&t));
        // The barrels': the program takes the layer's color alone, and the gloss from the picture.
        t.layers[1].pixel_shader = b"+mov r0.a, c4.a ; material
 mad r0.rgb, r1, t1.a, r0 ; gloss
"
        .to_vec();
        assert!(!alpha_from_picture(&t));
        // With no layer kept at high detail, the first is drawn.
        t.layers[1].flags_set = 0x0010_0000;
        assert!(std::ptr::eq(drawn_layer(&t).unwrap(), &t.layers[0]));
        assert!(!alpha_from_picture(&t));
        assert!(program_alpha_from_texture(b"mov r0.a, t0.a"));
        // A template's parameter turns its alpha test on: the leaves'.
        let mut leaves = template();
        assert!(!tests_alpha(&leaves, &[]));
        let mut test = cull_parameter(4010, 1);
        test.fields[0].words[0] = ALPHA_TEST_FIELD;
        leaves.parameters.parameters.push(test);
        assert!(tests_alpha(&leaves, &[]));
        assert!(!program_alpha_from_texture(b"mov r0.rgb, t1"));
    }

    /// A glow (the beam over a vault's last portal): AC2 adds the material to what is drawn
    /// behind it, by the layer it draws at high detail; one blended over what is behind it is not
    /// added.
    #[test]
    fn a_material_whose_drawn_layer_keeps_what_is_behind_whole_is_added_to_the_scene() {
        let mut t = template();
        t.layers[0].dest_blend = 6;
        assert!(!adds(&t), "blended over what is behind it");
        t.layers[0].dest_blend = BLEND_ONE;
        assert!(adds(&t));
        // The layer drawn at high detail decides.
        t.layers[0].flags_set = 0x0011_0000;
        let mut high = t.layers[0].clone();
        high.flags_set = 0x0024_0000;
        high.dest_blend = 6;
        t.layers.push(high);
        assert!(!adds(&t));
    }

    /// The beam over the Arwic inner vault's last portal, a material of the vault's own room
    /// mesh, is drawn added to the scene, as AC2 adds it; the vault's walls are not.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn the_inner_vaults_beam_is_added_to_the_scene_and_its_walls_are_not() {
        use dereth_assets::Decode as _;
        let dir = auberean_dat::testing::require_target_install();
        let ac2 = Ac2::open(&dir).expect("opens");
        let (mut pictures, mut out, mut made) =
            (Pictures::default(), Records::default(), BTreeMap::new());
        let mut ids = crate::records::Ids::block(0xC000, 0xCFFF);
        let mut kind_of = |mi: u32| {
            let (s, _, way) = surface_of(
                &ac2,
                mi,
                2,
                None,
                &mut pictures,
                &mut ids,
                &mut out,
                &mut made,
            )
            .expect("made");
            let (id, _) = s.expect("drawn");
            let surface = Surface::decode_payload(id, &out.0[&id]).expect("a surface");
            (surface.surface_type, way)
        };
        assert_eq!(
            kind_of(0x3100_03EF),
            (
                SURFACE_IMAGE | SURFACE_ALPHA | SURFACE_ADDITIVE,
                Shown::ADDED
            )
        );
        let (wall, _) = kind_of(0x3100_03EB);
        assert_eq!(wall & SURFACE_ADDITIVE, 0, "{wall:#x}");
    }

    #[test]
    fn a_material_shows_the_picture_its_last_modifier_names_the_looks_after_the_instances() {
        let own = modifier(vec![
            picture(DIFFUSE_MAP, 0x4010_0061),
            picture(3011, 0x4010_0062),
        ]);
        let look = modifier(vec![picture(DIFFUSE_MAP, 0x4010_0063)]);
        assert_eq!(
            shown_by(&template(), std::slice::from_ref(&own)),
            Shown::Picture(0x4010_0061)
        );
        assert_eq!(
            shown_by(&template(), &[own, look]),
            Shown::Picture(0x4010_0063)
        );
    }

    #[test]
    fn a_material_whose_modifiers_name_no_picture_is_drawn_in_its_color() {
        let none = modifier(vec![picture(DIFFUSE_MAP, 0)]);
        assert_eq!(shown_by(&template(), &[none]), Shown::Color([1.0; 4]));
        assert_eq!(shown_by(&template(), &[]), Shown::Color([1.0; 4]));
    }

    #[test]
    fn a_material_made_clear_is_not_drawn_whatever_its_picture() {
        let clear = modifier(vec![picture(DIFFUSE_MAP, 0), color([1.0, 1.0, 1.0, 0.0])]);
        assert_eq!(shown_by(&template(), &[clear]), Shown::Clear);
        let pictured = modifier(vec![picture(DIFFUSE_MAP, 0x4000_0315)]);
        let look = modifier(vec![color([1.0, 1.0, 1.0, 0.0])]);
        assert_eq!(shown_by(&template(), &[pictured, look]), Shown::Clear);
        let mut opaque = template();
        opaque.layers[0].source_blend = 2;
        let clear = modifier(vec![color([1.0, 1.0, 1.0, 0.0])]);
        assert_eq!(
            shown_by(&opaque, &[clear]),
            Shown::Color([1.0, 1.0, 1.0, 0.0])
        );
    }

    #[test]
    fn a_modifier_changes_only_what_its_template_names() {
        let mut bare = template();
        bare.parameters.parameters.clear();
        bare.layers[0].stages[0].texture = auberean_primitives::DataId(0x4000_0111);
        let m = modifier(vec![picture(DIFFUSE_MAP, 0x4000_0222), color([0.0; 4])]);
        assert_eq!(shown_by(&bare, &[m]), Shown::Picture(0x4000_0111));
    }

    /// A waveform parameter `name` whose base is `base`.
    fn wave(name: u32, base: f32) -> auberean_assets::material::MaterialParameter {
        let mut data = vec![0u8; 44];
        data[4..8].copy_from_slice(&base.to_le_bytes());
        parameter(name, 1000, data)
    }

    /// A template as AC2's detailed walls' are: a simple layer, and the one drawn at high detail,
    /// whose second stage the detail picture's parameter writes, at a scale of 10 across and down.
    fn detailed() -> Material {
        let mut t = template();
        t.layers[0].flags_set = 0x0021_0000;
        let mut high = t.layers[0].clone();
        high.flags_set = 0x0024_0000;
        t.layers.push(high);
        let mut detail = picture(DETAIL_MAP, 0x4000_0094);
        detail.fields = vec![auberean_assets::material::ParameterField {
            words: [STAGE_TEXTURE_FIELD, 3000, 1, 1],
        }];
        t.parameters.parameters.push(detail);
        t.parameters.parameters.push(wave(DETAIL_SCALE[0], 10.0));
        t.parameters.parameters.push(wave(DETAIL_SCALE[1], 10.0));
        t
    }

    #[test]
    fn a_material_is_detailed_only_where_the_layer_ac2_draws_takes_its_detail_picture() {
        let t = detailed();
        assert_eq!(detail_stage(&t, &[]), Some((0x4000_0094, [10.0, 10.0])));
        // An instance's modifier names another picture and scale; the flat picture details
        // nothing.
        let other = modifier(vec![
            picture(DETAIL_MAP, 0x4000_0011),
            wave(DETAIL_SCALE[0], 8.0),
        ]);
        assert_eq!(
            detail_stage(&t, std::slice::from_ref(&other)),
            Some((0x4000_0011, [8.0, 10.0]))
        );
        let flat = modifier(vec![picture(DETAIL_MAP, NULL_DETAIL)]);
        assert_eq!(detail_stage(&t, &[flat]), None);
        // A template whose detail parameter writes only a layer AC2 does not draw, or no stage at
        // all, is drawn without a detail, whatever picture its instance names.
        let mut low = detailed();
        low.parameters.parameters[2].fields[0].words[2] = 0;
        assert_eq!(detail_stage(&low, std::slice::from_ref(&other)), None);
        let mut unwritten = detailed();
        unwritten.parameters.parameters[2].fields.clear();
        assert_eq!(detail_stage(&unwritten, &[other]), None);
    }

    #[test]
    fn a_picture_with_no_level_within_the_limit_is_taken_at_its_smallest() {
        assert_eq!(taken_at(&[(512, 256)], 256), Some(512));
        assert_eq!(
            taken_at(&[(1024, 1024), (512, 512), (256, 256)], 256),
            Some(256)
        );
        assert_eq!(taken_at(&[(2048, 1024), (1024, 512)], 256), Some(1024));
        assert_eq!(taken_at(&[], 256), None);
    }

    #[test]
    fn a_plain_color_is_written_as_its_red_green_and_blue() {
        assert_eq!(plain([1.0, 0.5, 0.0, 1.0]).color_value, Some(0xFFFF_8000));
        assert_eq!(plain([1.0; 4]).surface_type, SURFACE_SOLID);
    }
}
