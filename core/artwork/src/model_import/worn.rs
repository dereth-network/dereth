//! Models made for a body: each node is for one of the body's parts, and is brought into that
//! part's own space by where the body's setup rests it, however the scene was modeled. What
//! dresses the body takes a part's model as it lies there.

use std::collections::BTreeMap;

use dereth_assets::{Decode as _, GfxObj, Setup, SwVertex};
use dereth_gltf::vector;
use dereth_primitives::{DataId, EraId, Frame};
use glam::{Mat4, Quat, Vec3};

use super::Record;
use dereth_pack::error::{Error, Loc};

/// The body a model is made for, and which part of it a node is for, by the node's name, where
/// that isn't said by the name itself ([`part_of`]). The node `ground` is for none: it is what is
/// worn as it lies on the ground, and its vertices stay as they are written.
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    pub setup: DataId,
    pub parts: &'a BTreeMap<String, u32>,
    pub ground: Option<&'a str>,
}

/// Where a mesh was modeled, and the part of a body it is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Worn {
    pub setup: DataId,
    pub part: u32,
    /// The frame its vertices are in.
    pub at: Frame,
}

/// The part a node is for by its name: 9 for `part_09`.
#[must_use]
pub fn part_of(node: &str) -> Option<u32> {
    let digits = node.strip_prefix("part_")?;
    let plain = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    plain.then(|| digits.parse().ok())?
}

/// The name a node's model has in symbols: `chest-plate` for `Chest Plate`.
///
/// # Errors
/// A name with nothing in it that a symbol can have.
pub fn node_symbol(node: &str) -> Result<String, String> {
    let plain = |c: char| {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            c
        } else {
            '-'
        }
    };
    let out: String = node.chars().map(plain).collect();
    let out = out.trim_matches('-');
    if out.is_empty() {
        return Err(format!("{node:?} has no letter or digit to be named by"));
    }
    Ok(out.to_owned())
}

impl Body<'_> {
    /// The part the node `node` is for.
    pub(super) fn part(&self, node: &str) -> Result<u32, String> {
        let listed = self.parts.get(node).copied();
        listed.or_else(|| part_of(node)).ok_or_else(|| {
            format!(
                "which part of the body is {node:?} for? Name the node part_09, or list it: \
                 parts = {{ {node:?} = 9 }}"
            )
        })
    }
}

/// A frame as a transform that turns and moves only.
fn rigid(f: Frame) -> Mat4 {
    let r = Quat::from_xyzw(f.rotation.x, f.rotation.y, f.rotation.z, f.rotation.w).normalize();
    Mat4::from_rotation_translation(r, Vec3::new(f.origin.x, f.origin.y, f.origin.z))
}

/// Where the setup `id` rests each of its parts, `record` being a record of the files of `era`.
fn rests(
    at: &Loc,
    era: EraId,
    record: &dyn Fn(DataId) -> Option<(Vec<u8>, u16)>,
    id: DataId,
) -> Result<Vec<Frame>, Error> {
    let no = |why: String| Error::source(at, format!("the body {:#010X} {why}", id.raw()));
    let (bytes, _) = record(id).ok_or_else(|| no("is not in the files".into()))?;
    let setup = Setup::decode_payload_for(era, id, &bytes).map_err(|e| no(e.to_string()))?;
    let rest = setup.placement_frames.get(&0);
    let rest = rest.ok_or_else(|| no("rests its parts nowhere".into()))?;
    Ok(rest.frames.clone())
}

impl Record {
    /// The record for the body it is made for; nothing when it is for none.
    ///
    /// # Errors
    /// A body the files don't have, and a part the body doesn't have.
    pub fn fitted(
        &self,
        at: &Loc,
        era: EraId,
        record: &dyn Fn(DataId) -> Option<(Vec<u8>, u16)>,
    ) -> Result<Option<Self>, Error> {
        let rest_of = |setup: DataId, part: u32| {
            let all = rests(at, era, record, setup)?;
            all.get(part as usize).copied().ok_or_else(|| {
                let why = format!(
                    "the body {:#010X} has parts 0 to {}, and no part {part}",
                    setup.raw(),
                    all.len().saturating_sub(1)
                );
                Error::source(at, why)
            })
        };
        let mut out = self.clone();
        match &mut out {
            Self::Mesh {
                model,
                worn: Some(worn),
                ..
            } => {
                let rest = rest_of(worn.setup, worn.part)?;
                let by = rigid(rest).inverse() * rigid(worn.at);
                if !is_still(by) {
                    moved(model, by);
                }
            }
            Self::Setup {
                setup,
                worn: Some((body, parts)),
                ..
            } => {
                let frames = parts.iter().map(|p| rest_of(*body, *p));
                let frames = frames.collect::<Result<Vec<_>, _>>()?;
                for placement in setup.placement_frames.values_mut() {
                    placement.frames.clone_from(&frames);
                }
            }
            _ => return Ok(None),
        }
        Ok(Some(out))
    }
}

/// Whether `by` turns and moves nothing that can be seen: a node that was put where the body rests
/// the part, in numbers rounded to a tenth of a millimeter or so, has its vertices in the part's
/// space already, and they stay as they are.
fn is_still(by: Mat4) -> bool {
    let (_, turn, way) = by.to_scale_rotation_translation();
    way.length() < 0.001 && turn.xyz().length() < 0.001
}

/// Turns and moves all of `model` by `by`.
fn moved(model: &mut GfxObj, by: Mat4) {
    let there = |v: &mut SwVertex| {
        let (p, n) = (v.position, v.normal);
        v.position = vector(by.transform_point3(Vec3::new(p.x, p.y, p.z)));
        let n = by.transform_vector3(Vec3::new(n.x, n.y, n.z));
        v.normal = vector(n.normalize_or_zero());
    };
    model.vertex_array.vertices.iter_mut().for_each(there);
    let va = &model.vertex_array;
    if model.physics_bsp.is_some() {
        let again = dereth_builder::bsp::physics(va, &model.physics_polygons, true);
        model.physics_bsp = Some(again);
    }
    let drawing = dereth_builder::bsp::drawing(va, &model.polygons);
    let sphere = drawing.nodes.first().and_then(|n| n.sphere);
    model.sort_center = sphere.map_or(dereth_primitives::Vec3::ZERO, |s| s.center);
    model.drawing_bsp = Some(drawing);
}
