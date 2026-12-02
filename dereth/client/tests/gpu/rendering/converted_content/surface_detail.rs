//! A converted world's surfaces under their own detail (`CD-ac2-surface-detail`): a surface the
//! world's surface detail names is detailed by its own picture, laid on by a signed add, in place
//! of its class's detail, under Environment Detail Textures; a placed object's too, which no class
//! details. The game's own surfaces are the shared guard's ([`super`]).

use std::collections::BTreeSet;

use dereth_assets::motion::GfxObjDegradeInfo;
use dereth_assets::world::LandblockInfo;
use dereth_assets::{decode_any, Decode as _, DecodedAsset, GfxObj, Setup};
use dereth_dat::{DbType, RetailDatStore};
use dereth_primitives::DataId;

use super::{converted_world, detail_of, frame, moved, store, Place, HOLTBURG};

/// Every surface model `id` draws with: a model's own, or each of a setup's parts', each at every
/// level of detail it has.
fn surfaces_of(store: &RetailDatStore, id: DataId, out: &mut BTreeSet<u32>) {
    let model = |gfx: DataId, out: &mut BTreeSet<u32>| {
        let g = store
            .read_typed(DbType::GfxObj, gfx)
            .ok()
            .and_then(|b| GfxObj::decode_payload(gfx, &b).ok())?;
        out.extend(g.surfaces.iter().map(|s| s.raw()));
        g.did_degrade
    };
    let mut models = Vec::new();
    match id.raw() >> 24 {
        0x01 => models.push(id),
        0x02 => {
            if let Some(s) = store
                .read_typed(DbType::Setup, id)
                .ok()
                .and_then(|b| Setup::decode_payload(id, &b).ok())
            {
                models.extend(s.parts);
            }
        }
        _ => {}
    }
    for gfx in models {
        let Some(degrade) = model(gfx, out) else {
            continue;
        };
        if let Some(info) = store
            .read_typed(DbType::DegradeInfo, degrade)
            .ok()
            .and_then(|b| GfxObjDegradeInfo::decode_payload(degrade, &b).ok())
        {
            for level in info.degrades.iter().filter(|l| l.gfxobj_id.raw() != 0) {
                model(level.gfxobj_id, out);
            }
        }
    }
}

/// The surfaces the placed objects of Holtburg's yard and the blocks about it (the frame's land
/// radius) draw with, less every surface a building there draws with: only objects, which the
/// game details by no class.
fn holtburg_object_surfaces(store: &RetailDatStore) -> BTreeSet<u32> {
    let (mut objects, mut buildings) = (BTreeSet::new(), BTreeSet::new());
    let [bx, by] = HOLTBURG.to_be_bytes();
    for x in bx - 1..=bx + 1 {
        for y in by - 1..=by + 1 {
            let id = DataId((u32::from(x) << 24) | (u32::from(y) << 16) | 0xFFFE);
            let Some(info) = store
                .read_typed(DbType::Lbi, id)
                .ok()
                .and_then(|b| match decode_any(DbType::Lbi, id, &b).ok()? {
                    DecodedAsset::LandblockInfo(l) => Some::<LandblockInfo>(l),
                    _ => None,
                })
            else {
                continue;
            };
            for o in &info.objects {
                surfaces_of(store, o.id, &mut objects);
            }
            for b in &info.buildings {
                surfaces_of(store, b.id, &mut buildings);
            }
            // The rooms seen through the buildings' doorways, detailed by their own class.
            for n in 0..info.num_cells {
                let cell = DataId(id.raw() & 0xFFFF_0000 | (0x0100 + n));
                if let Some(DecodedAsset::EnvCell(c)) = store
                    .read_typed(DbType::Cell, cell)
                    .ok()
                    .and_then(|b| decode_any(DbType::Cell, cell, &b).ok())
                {
                    buildings.extend(c.surfaces.iter().map(|s| s.raw()));
                }
            }
        }
    }
    objects.difference(&buildings).copied().collect()
}

/// Behaviour: rendering.detail-textures.a-worlds-surface-detail-details-its-own-surfaces
/// **A named surface takes its own detail, under the same option.** With a surface detail naming
/// Holtburg's surfaces, each detailed by another picture than its class's and laid on by a signed
/// add, the environment detail moves Holtburg's pixels away from the frame its class's detail
/// draws; with the option off, the frame is the plain one byte for byte: no detail at all.
///
/// Oracle: the retail dats, a surface detail written for them; a GPU device.
#[test]
fn a_surface_the_world_details_takes_its_own_picture_only_with_the_option_on() {
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-surface-detail").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let (class_on, _) = frame(&plain, &mut gpu, Place::Holtburg, true);
    let (off, _) = frame(&plain, &mut gpu, Place::Holtburg, false);
    assert!(
        moved(&class_on, &off) > 0,
        "the class's detail moves nothing here, so this cannot see"
    );
    // The landscape class's picture, which no building or room is detailed by, for every surface
    // of the portal file's first 64 K surface ids: Holtburg's buildings' and rooms' among them.
    let world = std::sync::Arc::new(converted_world(
        &scratch,
        "every",
        &[(
            dereth_assets::ac2_content::SURFACE_DETAIL,
            detail_of(0x0800_0000..0x0801_0000, 0x0500_1786).encode(),
        )],
    ));
    let (own_on, _) = frame(&world, &mut gpu, Place::Holtburg, true);
    let (own_off, _) = frame(&world, &mut gpu, Place::Holtburg, false);
    let changed = moved(&class_on, &own_on);
    eprintln!(
        "surface detail: {changed} of {} bytes moved from the class's detail",
        class_on.len()
    );
    assert!(
        changed > 0,
        "the surfaces' own detail drew nothing of its own"
    );
    assert_eq!(
        moved(&off, &own_off),
        0,
        "with the option off, a surface's own detail was still drawn"
    );
}

/// Behaviour: rendering.detail-textures.a-worlds-surface-detail-details-its-placed-objects
/// **A placed object's named surface takes its own detail, where no class details it.** With a
/// surface detail naming the surfaces Holtburg's placed objects draw with, and none its buildings
/// do, the environment detail moves the yard's pixels away from the game's own frame, whose
/// objects take no detail; with the option off, the frame is the plain one byte for byte.
///
/// Oracle: the retail dats, a surface detail written for them; a GPU device.
#[test]
fn a_placed_objects_surface_the_world_details_takes_its_own_picture_only_with_the_option_on() {
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-object-detail").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let surfaces = holtburg_object_surfaces(&plain);
    assert!(
        !surfaces.is_empty(),
        "Holtburg's objects draw with no surface of their own"
    );
    let (on, _) = frame(&plain, &mut gpu, Place::Holtburg, true);
    let (off, _) = frame(&plain, &mut gpu, Place::Holtburg, false);
    // The landscape class's picture, which no object is detailed by.
    let world = std::sync::Arc::new(converted_world(
        &scratch,
        "objects",
        &[(
            dereth_assets::ac2_content::SURFACE_DETAIL,
            detail_of(surfaces.iter().copied(), 0x0500_1786).encode(),
        )],
    ));
    let (own_on, _) = frame(&world, &mut gpu, Place::Holtburg, true);
    let (own_off, _) = frame(&world, &mut gpu, Place::Holtburg, false);
    let changed = moved(&on, &own_on);
    eprintln!(
        "object detail: {} surfaces named, {changed} of {} bytes moved",
        surfaces.len(),
        on.len()
    );
    assert!(changed > 0, "the objects' own detail drew nothing");
    assert_eq!(
        moved(&off, &own_off),
        0,
        "with the option off, an object's own detail was still drawn"
    );
}
